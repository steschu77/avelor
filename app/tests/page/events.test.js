import { equal, test } from './harness.js';
import { later } from './clock.js';
import { timeNow } from '../../static/core/clock.js';
import { localDay } from '../../static/core/format.js';
import { entities } from '../../static/model/entities.js';
import { NO_FILTER, store } from '../../static/model/state.js';
import '../../static/model/events.js';

// A frame runs at once; a timeout when `pass` reaches its time.
let timers = [];
globalThis.requestAnimationFrame = run => run();
globalThis.setTimeout = (run, ms = 0) => {
  const timer = { run, at: Date.now() + ms };
  timers.push(timer);
  return timer;
};
globalThis.clearTimeout = timer => {
  timers = timers.filter(one => one !== timer);
};

// `ms` pass, each timeout run at its time.
function pass(ms) {
  const end = Date.now() + ms;
  for (;;) {
    const next = timers.reduce((first, one) => (!first || one.at < first.at ? one : first), null);
    if (!next || next.at > end) break;
    later(Math.max(0, next.at - Date.now()));
    timers = timers.filter(one => one !== next);
    next.run();
  }
  later(Math.max(0, end - Date.now()));
}

const receive = (ev, data) => globalThis.host.receive(JSON.stringify({ ev, data }));
const doc = (id, title = id) => ({ id, kind: 'document', title, path: `${id}.doc.md`, topics: [], labels: [], threads: [] });
const rev = () => store.getState().entities_rev;

// What the lenses render takes: the clock moves on while they do.
let rendering = 0;
store.subscribe(state => state.entities_rev, () => later(rendering));

test("the vault's clock is set as its indexing starts, and back by another vault", () => {
  const vault = today => ({ state: 'indexing', name: 'v', path: '/v', total: 0, today });
  receive('vault', vault('2024-02-29'));
  equal(localDay(timeNow()), '2024-02-29');
  receive('vault', { ...vault('2024-02-29'), state: 'open' });
  equal(localDay(timeNow()), '2024-02-29');
  receive('vault', vault(null));
  equal(localDay(timeNow()), localDay(new Date()));
});

test('a deleted topic closes its page and leaves the filter', () => {
  for (const id of ['p', 'q']) receive('entity', { ...doc(id), kind: 'topic', topic: {} });
  store.setState({ shown_topic: 'p', filter: { ...NO_FILTER, topics: ['p', 'q'] } });
  receive('entity_deleted', { id: 'q' });
  equal([store.getState().shown_topic, store.getState().filter.topics], ['p', ['p']]);
  receive('entity_deleted', { id: 'p' });
  equal([store.getState().shown_topic, store.getState().filter.topics], [null, []]);
  receive('entity', { ...doc('r'), kind: 'topic', topic: {} });
  store.setState({ filter: { ...NO_FILTER, not_topics: ['r'] } });
  receive('entity_deleted', { id: 'r' });
  equal(store.getState().filter.not_topics, []);
});

test('the files an indexing brings are shown paced, and all of them once the vault is open', () => {
  receive('vault', { state: 'indexing', name: 'Test', path: '/v', total: 4 });
  const start = rev();
  receive('entity', doc('a'));
  equal([entities.has('a'), rev()], [true, start]);
  pass(999);
  equal(rev(), start);
  rendering = 3000;
  pass(1);
  equal(rev(), start + 1);

  // Twice the 3 s the render took.
  receive('entity', doc('b'));
  pass(5999);
  equal(rev(), start + 1);
  rendering = 0;
  pass(1);
  equal(rev(), start + 2);

  receive('entity', doc('a', 'renamed'));
  equal(rev(), start + 3);
  receive('entity', doc('c'));
  equal(rev(), start + 3);
  receive('vault', { state: 'open', name: 'Test', path: '/v', total: 4 });
  equal([rev(), store.getState().vault_state], [start + 4, 'open']);
  pass(10000);
  equal(rev(), start + 4);

  receive('entity', doc('d'));
  equal(rev(), start + 5);
});
