import { equal, test } from './harness.js';
import { vault } from './vault.js';
import { topics } from '../../static/model/entities.js';
import { BLUEPRINTS, checksOf } from '../../static/model/blueprint.js';
import { store } from '../../static/model/state.js';
import { moneyOf, nextOf, topicGroups } from '../../static/model/topics.js';

const now = new Date();
const day = n => {
  const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() + n);
  return [d.getFullYear(), d.getMonth() + 1, d.getDate()].map(part => String(part).padStart(2, '0')).join('-');
};
const topic = (id, block = {}, more = {}) => ({ id, kind: 'topic', title: id, topic: block, ...more });
const doc = (id, more = {}) => ({ id, kind: 'document', title: id, topics: ['p'], ...more });
const task = (id, due, status = 'todo') => doc(id, { kind: 'task', task: { status, due } });
const event = (id, date, more = {}) => doc(id, { kind: 'event', date, event: { ...more } });
const contact = (id, circle) => ({ id, kind: 'contact', title: id, contact: { type: 'person', circle } });
const statement = (id, account, ...transactions) => ({ id, kind: 'statement', title: '', statement: { account, transactions } });
const pays = (id, date, amount, more = {}) => ({ id, date, amount, 'linked-to': ['p'], ...more });

const next = () => nextOf('p', checksOf('p', topics.get('p').topic), now)
  .map(item => [(item.doc ?? item.recurring ?? item.event)?.id ?? item.payment.name, item.overdue]);
const money = () => {
  const { newest, ...rest } = moneyOf('p', topics.get('p').topic) ?? { newest: [] };
  return [newest.map(({ transaction }) => transaction.id), rest];
};

function withKinds(run) {
  BLUEPRINTS.push(...['project', 'travel', 'car', 'pet'].map(name => ({ name, facts: [], ends: [] })));
  try {
    run();
  } finally {
    BLUEPRINTS.length = 0;
  }
}

test('the tiles by group: a thing is ours without an owner, or with one of the household', () => withKinds(() => {
  vault(contact('me', 'close'), contact('kid', 'household'), contact('friend', 'close'),
    topic('plain'), topic('trip', { blueprint: 'travel', owner: ['@friend'] }, { starred: true }), topic('cat', { blueprint: 'pet' }),
    topic('mine', { blueprint: 'car', owner: ['@me'] }), topic('theirs', { blueprint: 'car', owner: ['@friend', '@kid'] }),
    topic('pickup', { blueprint: 'car', owner: ['@friend'] }), topic('typed', { blueprint: 'car', owner: ['Diesel'] }),
    topic('sold', { blueprint: 'car' }, { archived: true }), topic('done', {}, { archived: true }));
  store.setState({ me: ['me'] });
  const groups = Object.entries(topicGroups()).map(([name, list]) => [name, list.map(one => one.id)]);
  store.setState({ me: [] });
  equal(groups, [['projects', ['trip', 'plain']], ['ours', ['cat', 'mine', 'theirs']], ['others', ['pickup', 'typed']], ['gone', ['sold', 'done']]]);
}));

test('what comes next is by day, what has none last', () => {
  vault(topic('p', { payments: [{ name: 'Deposit', due: day(3) }, { name: 'Rest' }] }),
    task('someday', null), task('late', day(-2)), task('soon', day(5)), task('over', day(1), 'done'),
    event('later', day(9)), event('first', day(4)), event('off', day(1), { status: 'cancelled' }), event('past', day(-9)));
  equal(next(), [['late', true], ['Deposit', false], ['first', false], ['soon', false], ['someday', false], ['Rest', false]]);
});

test('what stands under Missing is not next too', () => {
  vault(topic('p', { checks: ['deadlines', 'payments'], payments: [{ name: 'Deposit', due: day(-3) }, { name: 'Rest', due: day(3) }] }),
    task('late', day(-2)), task('soon', day(5)));
  equal(next(), [['Rest', false], ['soon', false]]);
});

test('the next event is the first to start, a timed one before the day of another', () => {
  const nextEvent = (...events) => {
    vault(topic('p'), ...events);
    return next().map(([id]) => id);
  };
  equal(nextEvent(event('stay', day(-2), { end: day(2) }), event('train', day(1))), ['train']);
  equal(nextEvent(event('hotel', day(1), { end: day(4) }), event('flight', `${day(1)}T10:00:00`)), ['flight']);
  equal(nextEvent(event('hotel', day(1), { end: day(4) }), event('flight', `${day(2)}T10:00:00`)), ['hotel']);
  equal(nextEvent(event('weekly', day(-10), { schedule: ['RRULE:FREQ=WEEKLY'] }), event('later', day(6))), ['weekly']);
});

test("the next of each of the topic's recurring payments", () => {
  const recurring = (id, more = {}) => doc(id, {
    kind: 'recurring-payment',
    'recurring-payment': { account: 'a', schedule: ['RRULE:FREQ=MONTHLY'], from: day(-20), amounts: [{ from: day(-20), amount: -50 }], ...more },
  });
  vault(topic('p'), recurring('rent'), recurring('ended', { until: day(-5) }), recurring('other', {}), { ...recurring('elsewhere'), topics: [] });
  equal(next().map(([id]) => id), ['rent', 'other']);
  equal(nextOf('p', checksOf('p', {}), now)[0].amount, -50);
});

test("the money is the newest transaction's year, without transfers", () => {
  vault(topic('p'),
    statement('s', 'a', pays('old', '2025-12-30', -7), pays('a1', '2026-01-02', -380), pays('a2', '2026-05-02', -165.1), pays('back', '2026-06-02', 20),
      pays('a3', '2026-07-02', -1), pays('move', '2026-08-02', -500, { transfer: 'there' }), { ...pays('other', '2027-01-01', -9), 'linked-to': [] }),
    statement('t', 'b', { id: 'there', date: '2026-08-02', amount: 500, transfer: 'move' }));
  equal(money(), [['a3', 'back', 'a2', 'a1'], { year: 2026, sum: -526.1 }]);
});

test('with a budget, all that was spent counts against it', () => {
  vault(topic('p', { facts: { budget: 1000 } }), statement('s', 'a', pays('old', '2025-12-30', -7), pays('new', '2026-01-02', -380), pays('back', '2026-06-02', 20)));
  equal(money(), [['back', 'new', 'old'], { budget: 1000, spent: 367 }]);
  vault(topic('p', { facts: { budget: 1000 } }));
  equal(money(), [[], { budget: 1000, spent: 0 }]);
});

test('a topic without a transaction or a budget has no money', () => {
  vault(topic('p', { facts: { budget: 'much' } }));
  equal(moneyOf('p', topics.get('p').topic), null);
});
