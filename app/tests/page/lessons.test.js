import { equal, test } from './harness.js';
import { vault } from './vault.js';
import { END, LESSONS, START, lessonAfter, lessonsDone, look, openLessons, showLesson, startLessons, stepsDone } from '../../static/model/lessons.js';
import { store } from '../../static/model/state.js';

const IDS = LESSONS.map(({ id }) => id);

// A vault of `metas` open in the Dashboard, no lesson begun, `done` done.
function begin(metas = [], done = []) {
  vault(...metas);
  store.setState({
    vault_state: 'open', selected_lens: 'dashboard', lesson: null, lesson_steps: {}, lesson_marked: false,
    prefs: { lessons_done: done.join(',') },
  });
}

// Open the lesson `id`, and the page as `state` has it.
const show = id => { showLesson(id); look(); };
const now = state => { store.setState(state); look(); };

test('the lessons open at the first page, then at the first one left, and start over', () => {
  begin();
  openLessons();
  equal(store.getState().lesson, START);
  for (let i = 1; i < IDS.length; i++) {
    begin([], IDS.slice(0, i));
    openLessons();
    equal(store.getState().lesson, IDS[i]);
  }
  begin([], IDS);
  openLessons();
  equal([store.getState().lesson, lessonsDone()], [START, []]);
  begin([], IDS.slice(0, 1));
  startLessons();
  equal([store.getState().lesson, lessonsDone()], [START, []]);
});

test('after each lesson the next, after the last the end', () => {
  equal(IDS.map(lessonAfter), [...IDS.slice(1), END]);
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
