import { equal, test } from './harness.js';
import { entity, vault } from './vault.js';
import {
  NO_TOPIC, addedBy, assistantConversations, calendarEntityOf, entities, entityOf, isLensChat, isOwnChat, knownThreads, likelyFirst, matchesFilter, me, parseContact,
  sourceKeyOf, threadMatchesFilter, threadMembers, threadOf, threadTopics, topicNames, topicScope, topics, topicsFor,
  topicsInOrder, topicsOf, watches,
} from '../../static/model/entities.js';
import { NO_FILTER, filterWithout, narrows, store } from '../../static/model/state.js';

const topic = (id, more = {}) => ({ id, kind: 'topic', title: id, ...more });
const doc = (id, more = {}) => ({ id, kind: 'document', title: id, ...more });
const thread = (id, more = {}) => ({ id, kind: 'thread', title: id, ...more });
const ids = list => list.map(one => one.id);
const shown = filter => [...entities.values()].filter(one => matchesFilter(one, { ...NO_FILTER, ...filter })).map(one => one.id);

test('the starred topics come first, the archived last, else as they arrived', () => {
  vault(topic('b'), topic('gone by', { archived: true }), topic('a'), topic('star', { starred: true }));
  equal(ids(topicsInOrder()), ['star', 'b', 'a', 'gone by']);
});

test("an entity's topics are those in the vault", () => {
  vault(topic('p'));
  equal([topicsOf({ topics: ['p', 'deleted'] }), topicsOf({})], [['p'], []]);
});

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
});

test('a filter narrows with any of its parts', () => {
  const parts = [{}, { topics: [NO_TOPIC] }, { sources: ['created'] }, { labels: ['x'] }, { words: { hits: new Map() } }];
  equal(parts.map(part => narrows({ ...NO_FILTER, ...part })), [false, true, true, true, true]);
});

test('labels as the filter are all carried', () => {
  vault(doc('a', { labels: ['x', 'y'] }), doc('b', { labels: ['x'] }), doc('c'));
  equal([shown({ labels: ['x'] }), shown({ labels: ['x', 'y'] })], [['a', 'b'], ['a']]);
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

test("a thread's members are by date, those without one first, else as they were made", () => {
  vault(
    doc('4', { threads: ['t'], date: '2027-07-09' }), doc('3', { threads: ['t'], date: '2027-07-08' }), doc('2', { threads: ['t'], date: '2027-07-08' }),
    doc('9', { threads: ['t'] }), doc('1', { threads: ['other'] }),
  );
  equal(ids(threadMembers('t')), ['9', '2', '3', '4']);
});

// A vault with the threads t and u.
function threaded(...metas) {
  vault(thread('t'), thread('u'), ...metas);
}

test("an entity's threads are those in the vault", () => {
  threaded(doc('a', { threads: ['dissolved', 'u', 't'] }), doc('b'));
  equal([knownThreads(entities.get('a')), knownThreads(entities.get('b'))], [['u', 't'], []]);
});

test("an entity's thread is the first in the vault", () => {
  threaded(doc('a', { threads: ['dissolved', 'u', 't'] }), doc('b'));
  equal([threadOf('a'), threadOf('b'), threadOf('gone')], ['u', undefined, undefined]);
});

const MEMBERS = [topic('p'), topic('q'), doc('1', { threads: ['t'], topics: ['q'] }), doc('2', { threads: ['t'], topics: ['p', 'q', 'deleted'] })];

test("a thread's topics are its members', each once", () => {
  vault(...MEMBERS);
  equal(threadTopics('t'), ['q', 'p']);
});

test('a thread is in the filter with one of its members', () => {
  vault(...MEMBERS);
  equal([threadMatchesFilter('t', { ...NO_FILTER, topics: ['p'] }), threadMatchesFilter('t', { ...NO_FILTER, topics: [NO_TOPIC] })], [true, false]);
});

test('something new starts in the topics of what it is for, else in the one selected', () => {
  threaded(topic('p'), topic('q'), doc('a', { topics: ['q'] }), doc('b'), doc('m', { threads: ['t'], topics: ['q'] }));
  store.setState({ filter: { ...NO_FILTER, topics: ['p'] } });
  equal(topicsFor('a'), ['q']);
  equal(topicsFor('t'), ['q']);
  equal([topicsFor('b'), topicsFor(null)], [['p'], ['p']]);
  for (const picked of [[NO_TOPIC], ['p', 'q']]) {
    store.setState({ filter: { ...NO_FILTER, topics: picked } });
    equal([topicsFor('b'), topicScope()], [[], null]);
  }
});

test("the names of an entity's topics, but under a single one", () => {
  vault(topic('p'), topic('q'));
  equal(topicNames({ topics: ['p', 'q', 'deleted'] }, NO_FILTER), 'p \u00b7 q');
  equal(topicNames({ topics: ['p'] }, { ...NO_FILTER, topics: ['p', 'q'] }), 'p');
  equal(topicNames({ topics: ['p'] }, { ...NO_FILTER, topics: ['p'] }), '');
});

test('the source of what was made in the app, and of what none brought', () => {
  equal([sourceKeyOf({ source: { created: {} } }), sourceKeyOf({ source: 'created' }), sourceKeyOf({ source: { web: {} } }), sourceKeyOf({})], ['created', 'created', null, null]);
});

test("the source of an email is its account's", () => {
  equal([sourceKeyOf({ kind: 'email', source: { remote: { account: 'g' } } }), sourceKeyOf({ kind: 'email', source: { remote: {} } }),
    sourceKeyOf({ kind: 'document', source: { remote: {} } }), sourceKeyOf({ kind: 'email', source: null })], ['g\nemail', 'files', null, null]);
});

test('the source of an event is the Google calendar its own syncs with', () => {
  vault(
    { id: 'family', kind: 'calendar', source: { remote: { account: 'g', remote: [{ 'calendar-id': 'fam@google' }] } } },
    { id: 'own', kind: 'calendar', source: { created: {} } }, { id: 'half', kind: 'calendar', source: { remote: { account: 'g', remote: [] } } },
  );
  equal(['family', 'own', 'half', 'gone'].map(id => sourceKeyOf({ kind: 'event', event: { calendar: id }, source: null })), ['g\ncalendar\nfam@google', null, null, null]);
  const made = id => sourceKeyOf({ kind: 'event', event: { calendar: id }, source: { created: {} } });
  equal(['family', 'own', undefined].map(made), ['g\ncalendar\nfam@google', 'created', 'created']);
});

test('the source of a scan or an import is its folder watch, a scan without one is a file', () => {
  equal([sourceKeyOf({ source: { scan: { watch: 'w1' } } }), sourceKeyOf({ source: { scan: {} } })], ['watch:w1', 'files']);
});

test("the source of a statement is its account's watch, whichever imported it", () => {
  watches.clear();
  watches.set('w0', { id: 'w0', type: 'images', account: 'bank' });
  watches.set('w1', { id: 'w1', type: 'statements', account: 'savings' });
  watches.set('w3', { id: 'w3', type: 'statements', account: 'bank' });
  const imported = account => sourceKeyOf({ statement: { account }, source: { import: { watch: 'w2' } } });
  equal([imported('bank'), imported('other')], ['watch:w3', 'watch:w2']);
});

test("the calendar of the vault that syncs with one of Google's", () => {
  vault(
    { id: 'other', kind: 'calendar', source: { remote: { account: 'h', remote: [{ 'calendar-id': 'fam@google' }] } } },
    { id: 'family', kind: 'calendar', source: { remote: { account: 'g', remote: [{ 'sync-token': 'x' }, { 'calendar-id': 'fam@google' }] } } },
  );
  equal([calendarEntityOf('g', 'fam@google')?.id, calendarEntityOf('g', 'work@google')], ['family', null]);
});

test('the conversations with an AI on an entity, the newest first', () => {
  const chat = (id, date, more = {}) => ({ id, kind: 'conversation', date, source: { ai: {} }, linked_to: ['letter'], ...more });
  vault(
    chat('1', '2027-07-08'), chat('3', '2027-07-09'), chat('2', '2027-07-09'), chat('4', '2027-07-10', { source: { import: {} } }),
    chat('5', '2027-07-10', { linked_to: [] }), topic('house'), chat('6', '2027-07-08', { linked_to: ['house'] }),
  );
  equal(['letter', null, 'house'].map(item => ids(assistantConversations(item))), [['3', '2', '1'], ['5'], ['6']]);
  equal([isOwnChat, isLensChat].map(of => [...entities.values()].filter(of).map(doc => doc.doc_id)), [['5', '6'], ['5']]);
});

test('a contact of the vault, one named with an email, and one as written', () => {
  vault({ id: 'maya', kind: 'contact', title: 'Maya Yahnek' }, { id: 'nameless', kind: 'contact', title: '' });
  equal(parseContact('@maya'), { id: 'maya', name: 'Maya Yahnek' });
  equal(parseContact('@nameless').name, 'untitled');
  equal(parseContact('@gone'), { name: '@gone' });
  equal(parseContact('Maya <maya@example.org>'), { name: 'Maya', email: 'maya@example.org' });
  equal(parseContact('Shady Pines Properties'), { name: 'Shady Pines Properties' });
});

test('the user is the contact of the vault among those kept', () => {
  vault({ id: 'maya', kind: 'contact', title: 'Maya' }, { id: 'shop', kind: 'task', title: 'Shop' });
  for (const [kept, is] of [[[], null], [['elsewhere'], null], [['shop'], null], [['elsewhere', 'maya'], 'maya']]) {
    store.setState({ me: kept });
    equal(me(), is, kept.join());
  }
});

test('who added an entity is in its source, whichever it is', () => {
  for (const kind of ['created', 'file', 'remote', 'scan', 'web', 'ai', 'import']) {
    equal(addedBy({ source: { [kind]: { by: '@maya' } } }), '@maya', kind);
    equal(addedBy({ source: { [kind]: {} } }), null, kind);
  }
  equal([addedBy({ source: null }), addedBy({}), addedBy(null)], [null, null, null]);
});

test('an entity as the page keeps it', () => {
  const day = entityOf({ id: 'a', date: '2027-07-08', event: { end: '2027-07-10' } });
  equal([day.doc_id, day.date, day.end, day.all_day], ['a', new Date(2027, 6, 8), new Date(2027, 6, 10), true]);
  const task = entityOf({ id: 'b', date: '2027-07-08T10:00:00Z', task: { due: '2027-07-09', done: '2027-07-08T11:00:00Z' } });
  equal([task.all_day, task.due, task.done.getTime()], [false, new Date(2027, 6, 9), Date.UTC(2027, 6, 8, 11)]);
  equal(entityOf({ id: 'c' }).date, undefined);
});

test("the tests' entities are as the page keeps them", () => {
  for (const meta of [{ id: 'a', date: '2027-07-08', event: { end: '2027-07-10' } }, { id: 'b', date: '2027-07-08T10:00:00Z', task: { due: '2027-07-09' } }, { id: 'c' }]) {
    equal(entity(meta), entityOf(meta));
  }
  equal(topics.size, 0);
});

test('the likely links first: a shared thread, then a shared topic, the nearest in time, events last', () => {
  vault(topic('p'), thread('t', { date: '2027-01-09T10:00:00Z' }), doc('target', { topics: ['p'], threads: ['t'], date: '2027-01-10' }),
    doc('far', { topics: ['p'], date: '2026-01-10' }), doc('near', { topics: ['p'], date: '2027-01-11' }),
    doc('mate', { threads: ['t'], date: '2025-01-01' }), doc('other', { date: '2027-01-10' }), doc('undated'),
    { id: 'event', kind: 'event', title: 'event', event: {}, topics: ['p'], threads: ['t'], date: '2027-01-10' });
  equal(likelyFirst('target', ['other', 'undated', 'event', 'far', 'near', 'mate', 't']),
    ['t', 'mate', 'near', 'far', 'other', 'undated', 'event']);
});

test('without a target the nearest to now first', () => {
  vault(doc('old', { date: '2026-01-10' }), doc('soon', { date: '2027-01-20' }), doc('undated'));
  equal(likelyFirst(null, ['undated', 'old', 'soon'], new Date('2027-01-12')), ['soon', 'old', 'undated']);
});
