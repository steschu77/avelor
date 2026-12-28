import { equal, test } from './harness.js';
import { vault } from './vault.js';
import { threads } from '../../static/model/entities.js';
import { coveredMode, panelMode, setDayListed, dayShows } from '../../static/model/selection.js';

const NOTHING = {
  selected_lens: 'documents', selected_entity: null, selected_thread: null, selected_transaction: null, selected_leg: null,
  selected_new: null,
};
const event = id => ({ id, kind: 'event', title: id, event: {}, date: '2026-12-24' });

// A letter in the thread T, a note in none, a statement with a transaction,
// and a trip's two events.
function shown() {
  vault(
    { id: 'letter', kind: 'document', title: 'Letter', threads: ['T'] }, { id: 'note', kind: 'document', title: 'Note', threads: [] },
    { id: 'march', kind: 'statement', title: 'March', statement: { transactions: [{ id: 'rent', title: 'Rent' }] } },
    event('flight'), event('train'),
  );
  threads.clear();
  threads.set('T', { id: 'T', title: 'T' });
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
  ]) equal([selection, panelMode({ ...NOTHING, ...selection })], [selection, mode]);
});

test('what is beside the panel stays about what a new card covers', () => {
  shown();
  const covered = selection => coveredMode({ ...NOTHING, ...selection });
  equal(covered({ selected_entity: 'letter', selected_thread: 'T', selected_new: 'note' }), 'thread');
  equal(covered({ selected_entity: 'note', selected_new: 'note', selected_lens: 'calendar' }), 'document');
  equal(covered({ selected_entity: 'gone', selected_new: 'gone' }), 'none');
});

test('the day view lists what it was last drawn with', () => {
  setDayListed(['flight']);
  equal([dayShows('flight'), dayShows('note')], [true, false]);
  setDayListed([]);
});
