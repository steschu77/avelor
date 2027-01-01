import { equal, posted, test } from './harness.js';
import { entity, vault } from './vault.js';
import { NO_TOPIC, entities } from '../../static/model/entities.js';
import { reportEditing } from '../../static/model/documents.js';
import { duplicateEntity, forgetNew, makeNew } from '../../static/model/new-entry.js';
import { NO_FILTER, store } from '../../static/model/state.js';

const topic = id => ({ id, kind: 'topic', title: id, topic: {} });
const SHOWN = { selected_lens: 'documents', selected_entity: 'letter', selected_thread: null, selected_transaction: null, selected_leg: null, selected_new: null };
const selected = () => {
  const { selected_entity, selected_new } = store.getState();
  return [selected_entity, selected_new];
};

// Make a new `kind`, which the host answers as `id`.
async function made(id, kind, prefill) {
  const done = makeNew(kind, prefill);
  entities.set(id, entity({ id, kind, title: '', date: '2026-12-17T08:00:00Z' }));
  globalThis.host.receive(JSON.stringify({ re: posted.at(-1).id, ok: { id } }));
  await done;
}

// What the host is asked to make for a new `kind`, which it refuses.
async function asked(kind, prefill) {
  const done = makeNew(kind, prefill);
  const { id, args } = posted.at(-1);
  globalThis.host.receive(JSON.stringify({ re: id, err: { code: 'cancelled' } }));
  await done;
  return args;
}

test('a new entity starts untitled in the topic picked or shown, or in the one New here names', async () => {
  vault(topic('p'), topic('q'));
  store.setState({ filter: { ...NO_FILTER, topics: ['q'] } });
  equal(await asked('task'), { roles: { task: { status: 'todo' } }, title: '', topics: ['q'], labels: [] });
  equal((await asked('task', { topic: 'p' })).topics, ['p']);
  equal((await asked('task', { topics: ['p'], linked_to: 'letter' })).linked_to, 'letter');
  for (const picked of [[], [NO_TOPIC], ['p', 'q']]) {
    store.setState({ filter: { ...NO_FILTER, topics: picked } });
    equal((await asked('document')).topics, []);
  }
  store.setState({ selected_lens: 'topics', shown_topic: 'p' });
  equal((await asked('document')).topics, ['p']);
  store.setState({ selected_lens: 'documents', shown_topic: null });
});

test('a new event has its day, or what a gap lacks', async () => {
  vault();
  const { start, end, tz } = (await asked('event', { day: '2026-12-24' })).roles.event;
  equal([new Date(start).getHours(), new Date(end) - new Date(start), typeof tz], [9, 3600e3, 'string']);
  const stay = { type: 'stay', start: '2026-12-24', end: '2026-12-26', place: 'Bergen' };
  equal((await asked('event', { event: stay })).roles.event, stay);
});

test('a new entity is selected, and taken back the selection before it is again', async () => {
  vault({ id: 'letter', kind: 'document' });
  store.setState(SHOWN);
  await made('a', 'document');
  equal(selected(), ['a', 'a']);
  await made('b', 'task'); // in place of the first, which goes
  equal(selected(), ['b', 'b']);
  forgetNew('a');
  equal(selected(), ['b', 'b']);
  forgetNew('b');
  equal(selected(), ['letter', null]);
});

test('a new contact is the person or the organization picked', async () => {
  vault();
  equal((await asked('contact', { type: 'org' })).roles, { contact: { type: 'org' } });
  equal((await asked('contact')).roles, { contact: { type: 'person' } });
});

test('one made beside an entry leaves it selected', async () => {
  vault({ id: 'letter', kind: 'document' });
  store.setState(SHOWN);
  await made('a', 'task', { beside: true, linked_to: 'letter' });
  equal(selected(), ['letter', 'a']);
  forgetNew('a');
  equal(selected(), ['letter', null]);
});

test('the host hears of a new entity as edited until it is left', () => {
  posted.length = 0;
  store.setState({ ...SHOWN, selected_new: 'a' });
  reportEditing();
  reportEditing('a');
  store.setState({ selected_new: null });
  reportEditing();
  equal(posted.map(({ cmd, args }) => [cmd, args.ids]), [['set_editing', ['a']], ['set_editing', []]]);
});

test('a copy is titled so, in its calendar unless Google keeps that one, and shown as a new one', async () => {
  const copied = async id => {
    const done = duplicateEntity(id);
    const { id: re, cmd, args } = posted.at(-1);
    entities.set('copy', entity({ id: 'copy', kind: 'event', title: args.title, date: '2026-12-17T08:00:00Z' }));
    globalThis.host.receive(JSON.stringify({ re, ok: { id: 'copy' } }));
    await done;
    equal(cmd, 'duplicate_entity');
    return args;
  };
  const event = (id, calendar) => ({ id, kind: 'event', title: 'Dentist', event: { start: '2026-12-17T08:00:00Z', ...(calendar && { calendar }) } });
  vault(
    { id: 'letter', kind: 'document', title: 'Lease' }, { id: 'bare', kind: 'document', title: '' },
    { id: 'mine', kind: 'calendar', title: 'Mine' }, { id: 'theirs', kind: 'calendar', title: 'Theirs', access: 'read-only' },
    event('a', 'mine'), event('b', 'theirs'), event('c'),
  );
  store.setState(SHOWN);
  equal(await copied('letter'), { id: 'letter', title: 'card.copy_title' });
  equal(selected(), ['copy', 'copy']);
  equal((await copied('bare')).title, '');
  equal((await copied('a')).calendar, 'mine');
  equal((await copied('b')).calendar, null);
  equal('calendar' in await copied('c'), false);
});

test('New picked twice before the host answers makes one', async () => {
  vault();
  posted.length = 0;
  const first = makeNew('task');
  await makeNew('task');
  equal(posted.length, 1);
  globalThis.host.receive(JSON.stringify({ re: posted[0].id, err: { code: 'cancelled' } }));
  await first;
});
