import { equal, test } from './harness.js';
import { vault } from './vault.js';
import { entities, threads } from '../../static/model/entities.js';
import { commitExistingSelection, coveredMode, dayShows, panelMode, setDayListed, setSelection } from '../../static/model/selection.js';
import { store } from '../../static/model/state.js';

const NOTHING = {
  selected_lens: 'documents', selected_entity: null, selected_thread: null, selected_transaction: null, selected_leg: null,
  selected_new: null, selected_chat: null,
};
const event = id => ({ id, kind: 'event', title: id, event: {}, date: '2026-12-24' });

const chat = (id, linked_to) => ({ id, kind: 'conversation', title: id, source: { ai: {} }, linked_to, threads: [] });

// A letter in the thread T, a note in none, a statement with a transaction,
// a trip's two events, and a conversation about nothing, a topic and the note.
function shown() {
  vault(
    { id: 'letter', kind: 'document', title: 'Letter', threads: ['T'] }, { id: 'note', kind: 'document', title: 'Note', threads: [] },
    { id: 'march', kind: 'statement', title: 'March', statement: { transactions: [{ id: 'rent', title: 'Rent' }] } },
    event('flight'), event('train'), { id: 'T', kind: 'thread', title: 'T' }, { id: 'house', kind: 'topic', title: 'House' },
    chat('open', []), chat('roof', ['house']), chat('asked', ['house', 'note']),
  );
}

// The table of panel.md#panel-state, its first row that fits deciding.
test('the panel shows what is selected', () => {
  shown();
  for (const [selection, mode] of [
    [{}, 'none'],
    [{ selected_entity: 'gone' }, 'none'],
    [{ selected_entity: 'note' }, 'document'],
    [{ selected_entity: 'letter', selected_thread: 'T' }, 'thread'],
    [{ selected_thread: 'T' }, 'thread'],
    [{ selected_thread: 'gone' }, 'none'],
    [{ selected_entity: 'note', selected_thread: 'T' }, 'document'],
    [{ selected_entity: 'flight', selected_leg: ['flight', 'train'] }, 'leg'],
    [{ selected_entity: 'note', selected_leg: ['flight', 'train'] }, 'document'],
    [{ selected_entity: 'march', selected_transaction: 'rent' }, 'transaction'],
    [{ selected_entity: 'march', selected_transaction: 'gone' }, 'document'],
    [{ selected_entity: 'letter', selected_thread: 'T', selected_lens: 'calendar' }, 'day'],
    [{ selected_entity: 'letter', selected_new: 'note', selected_lens: 'calendar' }, 'new'],
    [{ selected_entity: 'letter', selected_new: 'gone' }, 'document'],
    [{ selected_entity: 'open' }, 'chat'],
    [{ selected_entity: 'roof', selected_lens: 'calendar' }, 'chat'],
    [{ selected_entity: 'open', selected_lens: 'assistant' }, 'document'],
    [{ selected_entity: 'roof', selected_lens: 'assistant' }, 'chat'],
    [{ selected_entity: 'roof', selected_new: 'note' }, 'new'],
    [{ selected_entity: 'asked' }, 'document'],
    [{ selected_chat: '' }, 'chat'],
    [{ selected_chat: 'house', selected_lens: 'calendar' }, 'chat'],
    [{ selected_chat: 'house', selected_lens: 'assistant' }, 'chat'],
    [{ selected_chat: '', selected_lens: 'assistant' }, 'none'],
  ]) equal([selection, panelMode({ ...NOTHING, ...selection })], [selection, mode]);
});

test('what is beside the panel stays about what a new card covers', () => {
  shown();
  const covered = selection => coveredMode({ ...NOTHING, ...selection });
  equal(covered({ selected_entity: 'letter', selected_thread: 'T', selected_new: 'note' }), 'thread');
  equal(covered({ selected_entity: 'note', selected_new: 'note', selected_lens: 'calendar' }), 'document');
  equal(covered({ selected_entity: 'gone', selected_new: 'gone' }), 'none');
  equal(covered({ selected_chat: '', selected_new: 'note' }), 'chat');
});

test('the day view lists what it was last drawn with', () => {
  setDayListed(['flight']);
  equal([dayShows('flight'), dayShows('note')], [true, false]);
  setDayListed([]);
});

const KEYS = ['selected_entity', 'selected_thread', 'selected_transaction', 'selected_leg', 'selected_new'];
const LEG = ['flight', 'train'];

// What is selected once `patch` is, from `from`: entity, thread, transaction,
// leg, new entity.
function after(from, patch) {
  store.setState({ ...NOTHING, ...from });
  setSelection(patch);
  const state = store.getState();
  return KEYS.map(key => state[key]);
}

test('an entity shows in the thread shown, else in its first', () => {
  shown();
  threads.set('U', { id: 'U', title: 'U' });
  entities.get('letter').threads.push('U');
  const letter = { selected_entity: 'letter' };
  equal(after({}, letter), ['letter', 'T', null, null, null]);
  equal(after({ selected_thread: 'U' }, letter), ['letter', 'U', null, null, null]);
  equal(after({ selected_thread: 'T' }, { ...letter, selected_thread: 'U' }), ['letter', 'U', null, null, null]);
  equal(after({ selected_thread: 'T' }, { selected_entity: 'note' }), ['note', null, null, null, null]);
});

test('a leg stays for its parts, until something else is shown', () => {
  shown();
  const leg = { selected_entity: 'flight', selected_leg: LEG };
  const then = (...patches) => {
    store.setState({ ...NOTHING, ...leg });
    patches.forEach(patch => setSelection(patch));
    return panelMode(store.getState());
  };
  const train = { selected_entity: 'train' };
  equal(then(train), 'leg');
  equal(then({ selected_entity: 'note' }, train), 'document');
  equal(then({ selected_entity: null, selected_thread: 'T' }, train), 'document');
  equal(then({ selected_entity: 'march', selected_thread: null, selected_transaction: 'rent' }, train), 'document');
});

test('a transaction goes with any other selection, also its statement', () => {
  shown();
  const rent = { selected_entity: 'march', selected_transaction: 'rent' };
  equal(after({ selected_new: 'note' }, rent), ['march', null, 'rent', null, null]);
  equal(after(rent, { selected_entity: 'march' }), ['march', null, null, null, null]);
  equal(after(rent, { selected_entity: null, selected_thread: 'T' }), [null, 'T', null, null, null]);
});

test('a new card is left for any other entity', () => {
  shown();
  const made = { selected_entity: 'note', selected_new: 'note' };
  equal(after(made, { selected_entity: 'note' }), ['note', null, null, null, 'note']);
  equal(after(made, { selected_entity: 'letter' }), ['letter', 'T', null, null, null]);
});

test('a new conversation is left for anything selected, not for a new card over it', () => {
  shown();
  const left = patch => {
    after({ selected_chat: 'house' }, patch);
    return store.getState().selected_chat;
  };
  equal(left({ selected_entity: 'note' }), null);
  equal(left({ selected_entity: null, selected_thread: 'T' }), null);
  equal(left({ selected_new: 'note' }), 'house');
  equal(left({ selected_entity: null, selected_thread: null, selected_chat: '' }), '');
});

test('the day or a new card alone leaves the rest', () => {
  shown();
  const leg = { selected_entity: 'flight', selected_leg: LEG };
  equal(after(leg, { selected_new: 'note' }), ['flight', null, null, LEG, 'note']);
  const day = new Date(2026, 11, 24);
  equal(after({ ...leg, selected_new: 'note' }, { selected_day: day }), ['flight', null, null, LEG, 'note']);
  equal(store.getState().selected_day, day);
});

test('an entity selected again is told, an edit that changes nothing is not', () => {
  shown();
  const rev = () => store.getState().selected_rev;
  const at = rev();
  setSelection({ selected_entity: 'letter' });
  setSelection({ selected_entity: 'letter' });
  equal(rev(), at + 2);
  setSelection({ selected_new: 'note' });
  commitExistingSelection(store.getState());
  equal(rev(), at + 2);
});

// What an edit's end leaves selected, `to` being what it selects.
function ended(from, to) {
  store.setState({ ...NOTHING, ...from });
  commitExistingSelection({ ...store.getState(), ...to });
  const state = store.getState();
  return KEYS.map(key => state[key]);
}

test("an edit's end leaves what it didn't change", () => {
  shown();
  const rent = { selected_entity: 'march', selected_transaction: 'rent' };
  const leg = { selected_entity: 'flight', selected_leg: LEG };
  equal(ended(rent, {}), ['march', null, 'rent', null, null]);
  equal(ended({ ...leg, selected_new: 'note' }, {}), ['flight', null, null, LEG, 'note']);
});

test("an edit's end shows what is left, a new card staying over it", () => {
  shown();
  const letter = { selected_entity: 'letter', selected_thread: 'T' };
  equal(ended({ ...letter, selected_new: 'note' }, { selected_entity: 'gone' }), [null, 'T', null, null, 'note']);
  equal(ended({ ...letter, selected_new: 'note' }, { selected_thread: 'gone' }), ['letter', null, null, null, 'note']);
  equal(ended({ selected_entity: 'letter', selected_new: 'note' }, { selected_thread: 'T' }), ['letter', 'T', null, null, null]);
});
