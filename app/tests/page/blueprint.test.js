import { equal, test } from './harness.js';
import { vault } from './vault.js';
import { topics } from '../../static/model/entities.js';
import {
  BLUEPRINTS, checksOf, detailsOpen, detailsPrefs, factsOf, kindIcon, kindOf, membersOf, newTopicBlock, topicCalendar,
  withBlueprint, withFact, withOwner,
} from '../../static/model/blueprint.js';

const TODAY = new Date(2027, 2, 15);
const topic = block => ({ id: 'p', kind: 'topic', title: 'P', topic: block });
const doc = (id, more = {}) => ({ id, kind: 'document', title: id, topics: ['p'], ...more });
const task = (id, due, status = 'open') => doc(id, { kind: 'task', task: { status, due } });
const statement = (...transactions) => ({ id: 's', kind: 'statement', title: '', statement: { account: 'a', transactions } });
const check = () => checksOf('p', topics.get('p').topic, TODAY);
const BLUEPRINT = { name: 'move', checks: ['deadlines', 'documents'], labels: ['move'] };

test('a topic takes the checks and the labels of its blueprint', () => {
  equal(newTopicBlock(BLUEPRINT), { blueprint: 'move', checks: ['deadlines', 'documents'], labels: ['move'] });
  equal(newTopicBlock({ name: 'plain', checks: [], labels: [] }), { blueprint: 'plain' });
});

test('a blueprint put on a topic leaves what it has', () => {
  equal(withBlueprint({ checks: ['budget', 'deadlines'], facts: { a: 1 } }, BLUEPRINT),
    { blueprint: 'move', checks: ['budget', 'deadlines', 'documents'], labels: ['move'], facts: { a: 1 } });
});

test('a topic with something of its own shows its details at first', () => {
  equal([{ blueprint: 'move' }, { facts: { a: 1 } }, { documents: [{}] }, { payments: [{}] }, { checks: ['budget'] }, { owner: ['Oma'] }, { ended: {} },
    { facts: {}, documents: [] }, {}, null].map(block => detailsOpen({}, 'p', block)),
  [true, true, true, true, true, true, true, false, false, false]);
});

test("a topic's details are open at first if they have something to show, then as they were left", () => {
  equal([detailsOpen({}, 'p', { blueprint: 'move' }), detailsOpen({}, 'p', { facts: { a: 1 } }), detailsOpen({}, 'p', {}), detailsOpen({}, 'p', null)],
    [true, true, false, false]);
  equal([detailsOpen({ details_shut: 'q,p' }, 'p', { blueprint: 'move' }), detailsOpen({ details_open: 'p', details_shut: '' }, 'p', {}),
    detailsOpen({ details_open: 'pp' }, 'p', {})], [false, true, false]);
});

test("a topic's fold is kept by its id in one list, out of the other", () => {
  equal(detailsPrefs({ details_open: 'a,p', details_shut: 'b' }, 'p', false), { details_open: 'a', details_shut: 'b,p' });
  equal(detailsPrefs({}, 'p', true), { details_open: 'p', details_shut: '' });
  equal(detailsPrefs({ details_open: 'p' }, 'p', true), { details_open: 'p', details_shut: '' });
});

test("a topic's own facts, as text", () => {
  equal(factsOf({ facts: { landlord: 'Shady Pines', rent: 1150 } }), [
    { name: 'landlord', label: 'landlord', type: 'text', value: 'Shady Pines' }, { name: 'rent', label: 'rent', type: 'text', value: 1150 },
  ]);
  equal(factsOf(null), []);
});

// The kinds of topics `run` sees: a project and a car.
function withKinds(run) {
  BLUEPRINTS.push(
    { name: 'project', icon: '#i-folder', owner: 'Responsible', facts: [{ name: 'due', label: 'Due', type: 'date' }], ends: ['done'] },
    { name: 'car', icon: '#i-vehicle-car', owner: 'Owner', facts: [{ name: 'plate', label: 'Plate', type: 'text', identifies: true }], ends: ['sold', 'gone'] },
  );
  try {
    run();
  } finally {
    BLUEPRINTS.length = 0;
  }
}

test('a topic without a kind, or with one the app does not know, is a project', () => withKinds(() => {
  equal([{}, { blueprint: 'boat' }, { blueprint: 'car' }].map(block => kindOf(block).name), ['project', 'project', 'car']);
  equal([kindIcon({}), kindIcon({ blueprint: 'car' })], ['#i-folder', '#i-vehicle-car']);
}));

test("a topic's facts start with its end and its owner", () => withKinds(() => {
  const facts = factsOf({ blueprint: 'car', owner: ['Oma'], ended: { on: '2026-10-10', as: 'sold' }, facts: { owner: 'x' } });
  equal(facts.map(({ part, name, label, type, value }) => [part, name, label, type, value]), [
    ['ended', ':ended', 'topic.ended.sold', 'date', '2026-10-10'], ['owner', ':owner', 'Owner', 'contacts', ['Oma']],
    [undefined, 'plate', 'Plate', 'text', null], [undefined, 'owner', 'owner', 'text', 'x'],
  ]);
  equal(factsOf({ ended: { as: 'melted' } }).map(fact => [fact.label, fact.value]), [['topic.ended.gone', null], ['Responsible', null], ['Due', null]]);
}));

test('a project that becomes a car keeps its day as a day', () => withKinds(() => {
  equal(factsOf({ blueprint: 'car', facts: { due: '2027-05-01' } }).at(-1), { name: 'due', label: 'Due', type: 'date', value: '2027-05-01' });
}));

test('an owner is set and, empty, removed', () => {
  equal(withOwner({ blueprint: 'car' }, ['@a']), { blueprint: 'car', owner: ['@a'] });
  equal([[], null].map(owner => withOwner({ owner: ['@a'] }, owner)), [{}, {}]);
});

test('a fact is set, changed and, empty, removed', () => {
  equal(withFact({ blueprint: 'move' }, 'rent', 1150), { blueprint: 'move', facts: { rent: 1150 } });
  equal(withFact({ facts: { rent: 1150, a: 1 } }, 'rent', 0).facts, { rent: 0, a: 1 });
  equal(['', null, undefined, []].map(value => withFact({ facts: { rent: 1150 } }, 'rent', value)), [{}, {}, {}, {}]);
});

test("a topic's calendar is one of the vault's", () => {
  vault(topic({ facts: { calendar: 'c' } }), { id: 'c', kind: 'calendar', title: 'C' });
  equal(topicCalendar('p'), 'c');
  vault(topic({ facts: { calendar: 'c' } }), doc('c'));
  equal([topicCalendar('p'), topicCalendar('gone')], [null, null]);
});

test('the members of a topic', () => {
  vault(topic({}), doc('a'), doc('b', { topics: ['other'] }), doc('c', { topics: ['other', 'p'] }));
  equal(membersOf('p').map(one => one.id), ['a', 'c']);
});

test('without checks nothing is missing', () => {
  vault(topic({ documents: [{ name: 'Lease' }], facts: { budget: 1 } }), task('late', '2027-03-01'));
  equal([check().missing, check().progress], [[], {}]);
});

test('an expected document is missing until one meets it, and again once that is too old', () => {
  const documents = [{ name: 'Lease', by: ['lease'] }, { name: 'Payslip', by: ['old', 'gone'], within: '3m' }, { name: 'Passport', by: [] }, { name: 'Bill', by: ['old', 'new'], within: '6w' }];
  vault(topic({ checks: ['documents'], documents }), doc('lease'), doc('old', { date: '2026-12-14' }), doc('new', { date: '2027-02-01' }));
  equal(check().missing.map(gap => [gap.expected.name, gap.index, gap.stale]), [['Payslip', 1, true], ['Passport', 2, false]]);
  equal(check().progress.documents, [2, 4]);
});

test('a span back counts its first day', () => {
  const met = (within, date) => {
    vault(topic({ checks: ['documents'], documents: [{ name: 'x', by: ['a'], within }] }), doc('a', { date }));
    return check().progress.documents[0] === 1;
  };
  equal([met('90d', '2026-12-15'), met('90d', '2026-12-14'), met('2w', '2027-03-01'), met('2w', '2027-02-28'), met('3m', '2026-12-15'), met('1y', '2026-03-15'), met('1y', '2026-03-14')],
    [true, false, true, false, true, true, false]);
  equal(met('soon', '2001-01-01'), true);
});

test('a month back from a month\'s end is the shorter month\'s last day', () => {
  vault(topic({ checks: ['documents'], documents: [{ name: 'x', by: ['a', 'b'], within: '1m' }] }), doc('a', { date: '2027-02-27' }));
  equal(checksOf('p', topics.get('p').topic, new Date(2027, 2, 31)).progress.documents, [0, 1]);
  vault(topic({ checks: ['documents'], documents: [{ name: 'x', by: ['a'], within: '1m' }] }), doc('a', { date: '2027-02-28' }));
  equal(checksOf('p', topics.get('p').topic, new Date(2027, 2, 31)).progress.documents, [1, 1]);
});

test('a payment past its day is missing until a transaction is linked to what it is for', () => {
  const payments = [{ name: 'Later' }, { name: 'Fee', due: '2027-03-15' }, { name: 'Deposit', for: 'bill', due: '2027-03-01' }, { name: 'Rent', for: 'lease', due: '2027-03-14' }];
  vault(topic({ checks: ['payments'], payments }), doc('bill'), doc('lease'), statement({ id: 'b', date: '2027-03-02', amount: -100, 'linked-to': 'bill' }));
  equal(check().missing.map(gap => gap.payment.name), ['Rent']);
  equal([check().progress.payments, check().next.map(item => item.payment.name)], [[1, 4], ['Rent', 'Fee', 'Later']]);
});

test('the payments awaited are next without their check too', () => {
  vault(topic({ payments: [{ name: 'Rent', due: '2027-03-01' }] }));
  equal([check().missing, check().next.length, check().progress], [[], 1, {}]);
});

test('a budget is spent by the transactions linked into the topic, transfers left out', () => {
  const transactions = [
    { id: 'a', date: '2027-03-01', amount: -80.1, 'linked-to': 'bill' }, { id: 'b', date: '2027-03-02', amount: 10, 'linked-to': 'p' },
    { id: 'c', date: '2027-03-02', amount: -500 }, { id: 'd', date: '2027-03-03', amount: -200, 'linked-to': 'p', transfer: 'e' },
  ];
  vault(
    topic({ checks: ['budget'], facts: { budget: 70 } }), doc('bill'), statement(...transactions),
    { id: 's2', kind: 'statement', title: '', statement: { account: 'b', transactions: [{ id: 'e', date: '2027-03-03', amount: 200, transfer: 'd' }] } },
  );
  equal(check().progress.budget, { spent: 70.1, budget: 70 });
  equal(check().missing.map(gap => [gap.rule, gap.spent]), [['budget', 70.1]]);
});

test('a budget that is none is not checked', () => {
  for (const budget of [undefined, '', 'some', 0, -5]) {
    vault(topic({ checks: ['budget'], facts: { budget } }));
    equal(check().progress, {});
  }
});

test('an open task past its day is missing, and the steps are the tasks done', () => {
  vault(topic({ checks: ['deadlines'] }), task('late', '2027-03-14'), task('today', '2027-03-15'), task('done', '2027-03-01', 'done'), task('whenever'));
  equal(check().missing.map(gap => gap.doc.id), ['late']);
  equal(check().progress.steps, [1, 4]);
});

test('what is next: the open tasks by their day, those without one last, then the payments', () => {
  vault(topic({ payments: [{ name: 'Rent', due: '2027-01-01' }] }), task('whenever'), task('b', '2027-04-02'), task('a', '2027-04-01'));
  equal(check().next.map(item => item.doc?.id ?? item.payment.name), ['a', 'b', 'whenever', 'Rent']);
});

test("a trip's checks are among a topic's, only those it has", () => {
  const facts = { home: 'Springfield', days: { from: '2027-07-08', to: '2027-07-10' } };
  vault(topic({ blueprint: 'travel', checks: ['nights'], facts }));
  equal([check().missing.map(gap => gap.rule), check().progress.nights], [['nights'], [0, 2]]);
  vault(topic({ blueprint: 'travel', checks: ['journeys'], sketch: { nights: 3 } }));
  equal([check().missing, check().later], [[], { nights: 3, journeys: 0 }]);
});

test('a budget spent to its end is kept', () => {
  vault(topic({ checks: ['budget'], facts: { budget: 70 } }), statement({ id: 'a', date: '2027-03-01', amount: -70, 'linked-to': 'p' }));
  equal([check().missing, check().progress.budget], [[], { spent: 70, budget: 70 }]);
});
