import { equal, test } from './harness.js';
import { put, remove, vault } from './vault.js';
import {
  END, LESSONS, LESSONS_START, START, TOUR, lessonAfter, lessonBefore, lessonsDone, look, openLessons, showLesson, startLessons, stepsDone,
} from '../../static/model/lessons.js';
import { NO_FILTER, store } from '../../static/model/state.js';

const IDS = LESSONS.map(({ id }) => id);

// A vault of `metas` open in the Dashboard, no lesson begun, `done` done, the
// introduction seen.
function begin(metas = [], done = []) {
  vault(...metas);
  store.setState({
    vault_state: 'open', selected_lens: 'dashboard', lesson: null, lesson_steps: {}, lesson_marked: false,
    prefs: { lessons_done: done.join(','), intro_seen: 'yes' },
  });
}

// Open the lesson `id`, and the page as `state` has it.
const show = id => { showLesson(id); look(); };
const now = state => { store.setState(state); look(); };

test('the lessons open at the first page, then at the first one left, and start over', () => {
  begin();
  openLessons();
  equal(store.getState().lesson, LESSONS_START);
  for (let i = 1; i < IDS.length; i++) {
    begin([], IDS.slice(0, i));
    openLessons();
    equal(store.getState().lesson, IDS[i]);
  }
  begin([], IDS);
  openLessons();
  equal([store.getState().lesson, lessonsDone()], [LESSONS_START, []]);
  begin([], IDS.slice(0, 1));
  startLessons();
  equal([store.getState().lesson, lessonsDone()], [START, []]);
});

test('the introduction comes first until it was seen or a lesson is done', () => {
  begin();
  store.setState({ prefs: {} });
  openLessons();
  equal(store.getState().lesson, START);
  store.setState({ prefs: { lessons_done: IDS[0] } });
  openLessons();
  equal(store.getState().lesson, IDS[1]);
});

test('the introduction, then each lesson, then the end; back into the introduction and through it', () => {
  begin();
  startLessons();
  const pages = [...TOUR, LESSONS_START, ...IDS, END];
  equal(pages.slice(0, -1).map(lessonAfter), pages.slice(1));
  equal([...TOUR.slice(1), LESSONS_START].map(lessonBefore), TOUR);
});

test('Lenses: the Timeline shown', () => {
  begin();
  show('lenses');
  store.setState({ lesson_marked: true });
  equal([stepsDone('lenses'), lessonsDone()], [0, []]);
  now({ selected_lens: 'calendar' });
  equal([stepsDone('lenses'), store.getState().lesson_marked], [0, true]);
  now({ selected_lens: 'timeline' });
  equal([stepsDone('lenses'), lessonsDone(), store.getState().lesson_marked], [1, ['lenses'], false]);
  now({ selected_lens: 'dashboard' });
  equal(stepsDone('lenses'), 1);
});

test('what is already true is ticked at once, but not while the vault is read or the card is closed', () => {
  begin();
  store.setState({ selected_lens: 'timeline', vault_state: 'indexing' });
  show('lenses');
  equal(stepsDone('lenses'), 0);
  store.setState({ lesson: null, vault_state: 'open' });
  look();
  equal(stepsDone('lenses'), 0);
  show('lenses');
  equal(stepsDone('lenses'), 1);
});

const doc = (id, more = {}) => ({ id, kind: 'document', title: id, topics: [], ...more });
const topic = (id, more = {}) => ({ id, kind: 'topic', title: id, topic: {}, ...more });
const filter = patch => now({ filter: { ...NO_FILTER, ...patch } });

test('Sources: one picked, then none', () => {
  begin([doc('a')]);
  show('sources');
  equal(stepsDone('sources'), 0);
  filter({ sources: ['files'] });
  equal(stepsDone('sources'), 1);
  filter({ sources: ['files', 'created'] });
  equal(stepsDone('sources'), 1);
  filter({ not_sources: ['files'] });
  equal(stepsDone('sources'), 1);
  filter({});
  equal([stepsDone('sources'), lessonsDone()], [2, ['sources']]);
});

test('Topics: one made, and an entry put into one', () => {
  begin([topic('old', { archived: true }), doc('a', { topics: ['old'] }), doc('b')]);
  show('topics');
  equal(stepsDone('topics'), 0);
  vault(topic('home'), doc('a', { topics: ['home'] }), doc('b'));
  look();
  equal(stepsDone('topics'), 1);
  remove('a'); // one less isn't to be made up for
  look();
  put(doc('b', { topics: ['home'] }));
  look();
  equal([stepsDone('topics'), lessonsDone()], [2, ['topics']]);
});

test('with a topic there only the dragging is left; what was in a topic before doesn\'t count', () => {
  begin([topic('home'), doc('a', { topics: ['home'] })]);
  show('topics');
  equal(stepsDone('topics'), 1);
});

test('Find: the words answered, then the box empty', () => {
  begin([doc('a')]);
  show('find');
  now({ words: 'roof' });
  equal(stepsDone('find'), 0);
  now({ filter: { ...NO_FILTER, words: { text: 'roof', terms: ['roof'], hits: new Map() } } });
  equal(stepsDone('find'), 1);
  now({ words: '', filter: NO_FILTER });
  equal([stepsDone('find'), lessonsDone()], [2, ['find']]);
});

test('Write: a new entry, then its title; one left untouched is gone, and the next counts', () => {
  const made = (id, title = '') => ({ ...doc(id), title, titled: Boolean(title) });
  begin([doc('a')]);
  show('write');
  equal(stepsDone('write'), 0);
  put(made('n1'));
  now({ selected_new: 'n1' });
  equal(stepsDone('write'), 1);
  remove('n1');
  now({ selected_new: null });
  equal(stepsDone('write'), 1);
  put(made('n2'));
  now({ selected_new: 'n2' });
  equal(stepsDone('write'), 1);
  // the title is saved as the card is left
  now({ selected_new: null });
  put(made('n2', 'A list for Saturday'));
  look();
  equal([stepsDone('write'), lessonsDone()], [2, ['write']]);
});

test('Import: a file that came in since, not one that was there or was written', () => {
  const scan = id => doc(id, { source: { scan: {} } });
  begin([scan('old')]);
  show('import');
  put(doc('own', { source: { created: {} } }));
  look();
  equal(stepsDone('import'), 0);
  put(scan('new'));
  look();
  equal([stepsDone('import'), lessonsDone()], [1, ['import']]);
});
