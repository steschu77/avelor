import { equal, test } from './harness.js';
import { vault } from './vault.js';
import {
  LESSONS_START, PUZZLES_END, PUZZLES_START, START, TOUR, answerPuzzle, forgetPuzzles, isPuzzle, leadsToPuzzles, lessonAfter,
  lessonBefore, lessonsDone, look, openLessons, openPuzzles, puzzlesDone, showLesson, stepSeen, stepsDone,
} from '../../static/model/lessons.js';
import { ELEANOR, FAMILY, MONEY_PIT, MOVERS, PUZZLES, TITLE, canSolve } from '../../static/model/puzzles.js';
import { NO_FILTER, store } from '../../static/model/state.js';

const IDS = PUZZLES.map(({ id }) => id);
const [, SHELBY] = PUZZLES.find(({ id }) => id === 'shelby').needs;

// A vault of `metas` open in the Dashboard, the puzzles `done` solved.
function begin(metas = [], done = []) {
  vault(...metas);
  store.setState({
    vault_state: 'open', selected_lens: 'dashboard', lesson: null, lesson_steps: {}, lesson_marked: false, calendar_month: '2027-01',
    prefs: { puzzles_done: done.join(','), intro_seen: 'yes' },
  });
}
const show = id => { showLesson(id); look(); };
const now = state => { store.setState(state); look(); };

test('the puzzles open at their first page, then at the first one left, and stay solved', () => {
  begin();
  openPuzzles();
  equal([store.getState().lesson, [PUZZLES_START, ...IDS].map(lessonAfter)], [PUZZLES_START, [...IDS, PUZZLES_END]]);
  begin([], IDS.slice(0, 2));
  openPuzzles();
  equal(store.getState().lesson, IDS[2]);
  begin([], IDS);
  openPuzzles();
  equal([store.getState().lesson, puzzlesDone()], [PUZZLES_END, IDS]);
  forgetPuzzles();
  equal([store.getState().lesson, puzzlesDone()], [PUZZLES_START, []]);
  equal([isPuzzle('title'), isPuzzle('sources')], [true, false]);
});

test('the introduction leads to what was opened', () => {
  begin();
  store.setState({ prefs: {} });
  openPuzzles();
  equal([store.getState().lesson, lessonAfter(TOUR.at(-1)), leadsToPuzzles(START)], [START, PUZZLES_START, true]);
  openLessons();
  equal([store.getState().lesson, lessonAfter(TOUR.at(-1)), leadsToPuzzles(START)], [START, LESSONS_START, false]);
  showLesson(PUZZLES_START);
  showLesson(lessonBefore(PUZZLES_START));
  equal([store.getState().lesson, lessonAfter(TOUR.at(-1))], [TOUR.at(-1), PUZZLES_START]);
});

test('a puzzle starts with nothing filtered or selected; a solved one leaves it', () => {
  begin();
  const before = { filter: { ...NO_FILTER, topics: [ELEANOR] }, words: 'mustang', selected_entity: TITLE, shown_topic: ELEANOR };
  store.setState(before);
  show('title');
  const { filter, words, selected_entity, shown_topic } = store.getState();
  equal([filter, words, selected_entity, shown_topic], [NO_FILTER, '', null, null]);
  begin([], ['title']);
  store.setState(before);
  show('title');
  equal(store.getState().words, 'mustang');
});

test('Find: the title opened, by the steps or not; Show me stays on', () => {
  begin();
  show('title');
  now({ lesson_marked: true });
  now({ selected_lens: 'documents' });
  equal([stepsDone('title'), store.getState().lesson_marked], [1, true]);
  now({ words: 'title' });
  equal(stepsDone('title'), 2);
  now({ selected_entity: TITLE });
  equal([puzzlesDone(), lessonsDone()], [['title'], []]);
  begin();
  show('title');
  now({ selected_entity: TITLE });
  equal(puzzlesDone(), ['title']);
});

test('Bank: solved by its answer alone', () => {
  begin();
  show('deposit');
  now({ selected_lens: 'topics', shown_topic: MONEY_PIT });
  equal(stepsDone('deposit'), 1);
  now({ filter: { ...NO_FILTER, topics: [MONEY_PIT] }, selected_lens: 'bank' });
  equal([stepsDone('deposit'), puzzlesDone()], [2, []]);
  answerPuzzle(0, false);
  equal([store.getState().lesson_answer, puzzlesDone()], [0, []]);
  answerPuzzle(2, true);
  equal([stepsDone('deposit'), puzzlesDone()], [3, ['deposit']]);
});

test('Calendar: October, both movers in any order, then the chat', () => {
  begin();
  show('movers');
  now({ selected_lens: 'calendar' });
  equal(stepsDone('movers'), 0);
  now({ calendar_month: '2026-10' });
  now({ selected_entity: MOVERS[1] });
  equal([stepsDone('movers'), stepSeen()], [1, [MOVERS[1]]]);
  now({ selected_entity: 'other' });
  now({ selected_entity: MOVERS[0] });
  equal(stepsDone('movers'), 2);
  now({ words: 'movers are here', selected_lens: 'documents' });
  now({ selected_entity: FAMILY });
  equal(stepsDone('movers'), 4);
});

test('Ask: Eleanor\'s page, then her conversation', () => {
  begin();
  show('shelby');
  now({ selected_lens: 'topics', shown_topic: ELEANOR });
  now({ selected_entity: SHELBY });
  equal(stepsDone('shelby'), 2);
});

test('what was deleted can\'t be solved', () => {
  begin();
  equal(canSolve('title'), false);
  begin([{ id: TITLE, kind: 'document', title: 'Certificate of Title' }]);
  equal([canSolve('title'), canSolve('movers')], [true, false]);
});
