import { equal, test } from './harness.js';
import { put, remove, vault } from './vault.js';
import { canGo, go, shownBefore } from '../../static/model/history.js';
import { topics } from '../../static/model/entities.js';
import { setSelection } from '../../static/model/selection.js';
import { NO_FILTER, store } from '../../static/model/state.js';

const NOTHING = { selected_entity: null, selected_thread: null, selected_new: null };
const DAY = new Date(2026, 11, 24);
const note = id => ({ id, kind: 'document', title: id, threads: [] });
const shownNow = () => new Promise(resolve => { setImmediate(resolve); });

// A vault just opened, nothing selected in the Documents lens.
async function opened(...more) {
  store.setState({ vault_state: 'indexing' });
  await shownNow();
  vault(
    note('a'), note('b'), note('c'), { ...note('letter'), threads: ['T', 'U'] }, { ...note('reply'), threads: ['T'] },
    { id: 'march', kind: 'statement', title: 'March', statement: { transactions: [{ id: 'rent', title: 'Rent' }] } },
    { id: 'T', kind: 'thread', title: 'T' }, { id: 'U', kind: 'thread', title: 'U' }, ...more,
  );
  setSelection(NOTHING, { selected_lens: 'documents', vault_op: null, vault_expanded: false });
  store.setState({ vault_state: 'open' });
  await shownNow();
}

async function select(patch, also) {
  setSelection(patch, also);
  await shownNow();
}

async function step(by) {
  const page = go(by);
  await shownNow();
  return page;
}

const shown = () => store.getState().selected_entity;

test('back and forward go through what was shown', async () => {
  await opened();
  equal([canGo(-1), canGo(1)], [false, false]);
  for (const id of ['a', 'b', 'c']) await select({ selected_entity: id });
  await step(-1);
  await step(-1);
  equal([shown(), canGo(-1), canGo(1)], ['a', true, true]);
  await step(1);
  equal(shown(), 'b');
  await step(-1);
  await step(-1);
  equal([shown(), canGo(-1), go(-1)], [null, false, undefined]);
});

test("a topic's page is a place of its own, the filter stays", async () => {
  const topic = id => ({ id, kind: 'topic', title: id, topic: {} });
  await opened(topic('p'), topic('q'), topic('r'));
  const show = async (selected_lens, shown_topic) => {
    store.setState({ selected_lens, shown_topic });
    await shownNow();
  };
  const at = () => {
    const { selected_lens, shown_topic } = store.getState();
    return [selected_lens, shown_topic];
  };
  store.setState({ shown_topic: null });
  await show('topics', null);
  for (const id of ['p', 'q', 'r']) await show('topics', id);
  await show('documents', 'r');
  store.setState({ filter: { ...NO_FILTER, topics: ['q'] } });
  await step(-1);
  equal(at(), ['topics', 'r']);
  topics.delete('q');
  await step(-1);
  equal([at(), store.getState().filter.topics], [['topics', 'p'], ['q']]);
  await step(-1);
  equal(at(), ['topics', null]);
  await step(-1);
  equal(at(), ['documents', null]);
  store.setState({ filter: NO_FILTER });
});

test('a thread, a transaction and a leg come back as they were', async () => {
  await opened();
  const { selected_thread, selected_transaction, selected_leg } = store.getState();
  equal([selected_thread, selected_transaction, selected_leg], [null, null, null]);
  await select({ selected_entity: 'letter', selected_thread: 'U' });
  await select({ selected_entity: null, selected_thread: 'T' });
  await select({ selected_entity: 'march', selected_thread: null, selected_transaction: 'rent' });
  await select({ selected_entity: 'a', selected_leg: ['a', 'b'] });
  await select({ selected_entity: 'c' });
  const seen = [];
  while (canGo(-1)) {
    await step(-1);
    const state = store.getState();
    seen.push([state.selected_entity, state.selected_thread, state.selected_transaction, state.selected_leg]);
  }
  equal(seen, [
    ['a', null, null, ['a', 'b']], ['march', null, 'rent', null], [null, 'T', null, null], ['letter', 'U', null, null],
    [null, null, null, null],
  ]);
});

test('a new conversation comes back, until it is begun or its topic is gone', async () => {
  const chat = { id: 'chat', kind: 'conversation', title: 'Chat', source: { ai: {} }, linked_to: ['house'], threads: [] };
  await opened({ id: 'house', kind: 'topic', title: 'House' }, chat);
  const NEW = { selected_entity: null, selected_thread: null, selected_chat: 'house' };
  const place = () => [shown(), store.getState().selected_chat];
  await select({ selected_entity: 'a' });
  await select(NEW);
  await select({ selected_entity: 'b' });
  await step(-1);
  equal(place(), [null, 'house']);
  await select({ selected_entity: 'chat' });
  await select({ selected_entity: 'c' });
  await step(-1);
  equal(place(), ['chat', null]);
  await step(-1);
  equal(place(), ['a', null]);

  await select(NEW);
  await select({ selected_entity: 'c' });
  topics.delete('house');
  await step(-1);
  equal(place(), ['a', null]);
});

test('a lens and an entity picked together are one step, the day one in the calendar only', async () => {
  await opened();
  await select({ selected_day: DAY });
  equal(canGo(-1), false);
  setSelection({ selected_entity: 'a' });
  await select({ selected_day: DAY }, { selected_lens: 'calendar' });
  await select({ selected_day: new Date(2026, 11, 25) });
  await select({ selected_entity: 'b' }, { selected_lens: 'documents' });
  await step(-1);
  equal([store.getState().selected_lens, store.getState().selected_day.getDate()], ['calendar', 25]);
  await step(-1);
  equal([shown(), store.getState().selected_day], ['a', DAY]);
  await step(-1);
  equal([shown(), store.getState().selected_lens, canGo(-1)], [null, 'documents', false]);
});

test('going elsewhere ends the way forward, and only the last places are kept', async () => {
  await opened();
  await select({ selected_entity: 'a' });
  await select({ selected_entity: 'b' });
  await step(-1);
  await select({ selected_entity: 'c' });
  equal(canGo(1), false);
  for (let i = 0; i < 120; i++) await select({ selected_entity: i % 2 ? 'a' : 'b' });
  let steps = 0;
  while (canGo(-1)) {
    await step(-1);
    steps++;
  }
  equal(steps, 99);
});

test('what is gone is passed over, and is there again once it is back', async () => {
  await opened();
  for (const id of ['a', 'b', 'c']) await select({ selected_entity: id });
  remove('b');
  await step(-1);
  equal(shown(), 'a');
  put(note('b'));
  await step(1);
  equal(shown(), 'b');
});

test('what shows in place of the one deleted takes its step', async () => {
  await opened();
  await select({ selected_entity: 'a' });
  await select({ selected_entity: 'b' });
  remove('b');
  await select(NOTHING);
  await step(-1);
  equal([shown(), canGo(1)], ['a', true]);
  await step(1);
  equal([shown(), canGo(1)], [null, false]);
});

test('a merged contact leads to the one kept', async () => {
  const contact = (id, merged) => ({ id, kind: 'contact', title: id, contact: { merged } });
  await opened(contact('anna'), contact('ann'));
  await select({ selected_entity: 'ann' });
  await select({ selected_entity: 'a' });
  remove('ann');
  put(contact('anna', ['ann']));
  await step(-1);
  equal(shown(), 'anna');
});

test('an entity that joins a thread is no other place', async () => {
  await opened();
  await select({ selected_entity: 'a' });
  put({ ...note('a'), threads: ['T'] });
  await select({ selected_entity: 'a', selected_thread: 'T' });
  await step(-1);
  equal(shown(), null);
});

test('a Workspace page is a place, a task over it none', async () => {
  await opened();
  await select({}, { vault_op: 'sources', vault_expanded: true });
  await select({}, { vault_op: 'email' });
  equal([canGo(-1), canGo(1)], [false, false]);
  await select({}, { vault_expanded: false });
  equal(await step(-1), 'sources');
  store.setState({ vault_op: 'sources', vault_expanded: true });
  await shownNow();
  equal(await step(-1), null);
});

test('the filter and the panel stay, a new card is left', async () => {
  await opened();
  const filter = { ...NO_FILTER, topics: ['p'], labels: ['x'] };
  await select({ selected_entity: 'a' });
  await select({ selected_entity: 'b' }, { filter, panel_size: 'closed' });
  await select({ selected_new: 'c' });
  await step(-1);
  const { panel_size, selected_new } = store.getState();
  equal([shown(), store.getState().filter, panel_size, selected_new], ['a', filter, 'closed', null]);
  store.setState({ panel_size: 'normal' });
});

test('another vault starts anew', async () => {
  await opened();
  await select({ selected_entity: 'a' });
  await opened();
  equal([canGo(-1), canGo(1)], [false, false]);
});

test('what was shown before, each once, the last one first', async () => {
  await opened();
  equal(shownBefore(), []);
  for (const id of ['a', 'b', 'a', 'c']) await select({ selected_entity: id });
  equal(shownBefore(), ['a', 'b']);
  await select({ selected_entity: null, selected_thread: 'T' });
  await select({ selected_entity: 'march', selected_thread: null, selected_transaction: 'rent' });
  equal(shownBefore(), ['T', 'c', 'a', 'b']);
  await select(NOTHING);
  equal(shownBefore()[0], 'march');
  remove('c');
  equal(shownBefore(), ['march', 'T', 'a', 'b']);
});

test('an entry gone back from is shown before, also after going elsewhere', async () => {
  await opened();
  for (const id of ['a', 'b']) await select({ selected_entity: id });
  await step(-1);
  equal(shownBefore(), ['b']);
  await select({ selected_entity: 'c' });
  equal([canGo(1), shownBefore()], [false, ['a', 'b']]);
});

test('a merged contact was shown before as the one kept, and another vault starts anew', async () => {
  const contact = (id, merged) => ({ id, kind: 'contact', title: id, contact: { merged } });
  await opened(contact('anna'), contact('ann'));
  for (const id of ['anna', 'ann', 'a']) await select({ selected_entity: id });
  remove('ann');
  put(contact('anna', ['ann']));
  equal(shownBefore(), ['anna']);
  await opened();
  equal(shownBefore(), []);
});
