// The lessons (ui.md#lessons): what each asks for, step by step, and how far
// the user is, in them and in the sample's puzzles (model/puzzles.js). No step
// is ticked by hand: the page's state says that one is done (`look`), in their
// order. Which are done is kept (the `lessons_done` and `puzzles_done`
// preferences); a step done is for this run only.

import { entities, ownTitleOf, sourceKeyOf, topics, topicsOf } from './entities.js';
import { PUZZLES } from './puzzles.js';
import { setSelection } from './selection.js';
import { NO_FILTER, savePrefs, store } from './state.js';

// A lesson's steps, each with `done(state, seen)`. `seen` is what the step
// remembers from before it was done: `seen(state, before)` makes it at every
// look, `before` the one of the last, null when the step begins.
export const LESSONS = [
  {
    id: 'sources',
    steps: [
      { done: ({ filter }) => filter.sources.length > 0 },
      // turned to "not ...", it still leaves something out
      { done: ({ filter }) => !filter.sources.length && !filter.not_sources.length },
    ],
  },
  {
    id: 'topics',
    steps: [
      { done: () => [...topics.values()].some(({ archived }) => !archived) },
      oneMore(() => [...entities.values()].reduce((n, doc) => n + topicsOf(doc).length, 0)),
    ],
  },
  { id: 'lenses', steps: [{ done: ({ selected_lens }) => selected_lens === 'timeline' }] },
  { id: 'find', steps: [{ done: ({ filter }) => filter.words !== null }, { done: ({ words }) => !words }] },
  {
    id: 'write',
    steps: [
      { done: ({ selected_new }) => selected_new !== null },
      // the entry made last: one left untouched is gone, and another counts
      { seen: ({ selected_new }, before) => selected_new ?? before, done: (state, id) => ownTitleOf(entities.get(id)) !== '' },
    ],
  },
  { id: 'import', steps: [oneMore(() => [...entities.values()].filter(doc => sourceKeyOf(doc) === 'files').length)] },
];

// A step done once there is one more of what `count()` counts than when it
// began; what goes meanwhile isn't made up for first.
function oneMore(count) {
  return { seen: (state, before) => Math.min(before ?? Infinity, count()), done: (state, seen) => count() > seen };
}

// The pages before the first lesson, the window as a whole and then each of
// its parts, and the one after the last (`lesson`).
export const START = 'start';
export const TOUR = [START, 'vault_panel', 'main_view', 'side_panel'];
export const END = 'end';

// The puzzles' first and last page.
export const PUZZLES_START = 'puzzles';
export const PUZZLES_END = 'puzzles_end';

// The two series the card shows, each with its pages in their order and the
// preference that keeps which of its `items` are done.
const SERIES = [
  { items: LESSONS, kept: 'lessons_done', pages: [...TOUR, ...LESSONS.map(({ id }) => id), END] },
  { items: PUZZLES, kept: 'puzzles_done', pages: [PUZZLES_START, ...PUZZLES.map(({ id }) => id), PUZZLES_END] },
];
const [OF_LESSONS, OF_PUZZLES] = SERIES;
const seriesOf = page => SERIES.find(({ pages }) => pages.includes(page));
const itemOf = id => seriesOf(id)?.items.find(item => item.id === id);

// Whether the page `lesson` is one of the puzzles'.
export const isPuzzle = lesson => OF_PUZZLES.pages.includes(lesson);

// The ids of the items done of a series, in their order.
function doneOf({ items, kept }) {
  const ids = (store.getState().prefs[kept] ?? '').split(',');
  return items.map(({ id }) => id).filter(id => ids.includes(id));
}
export const lessonsDone = () => doneOf(OF_LESSONS);
export const puzzlesDone = () => doneOf(OF_PUZZLES);

// How many steps of the lesson or puzzle `id` are done.
export const stepsDone = id => (doneOf(seriesOf(id)).includes(id) ? itemOf(id).steps.length : store.getState().lesson_steps[id] ?? 0);

// The lesson or puzzle `id` is done: kept.
function finish(id) {
  const series = seriesOf(id);
  const done = doneOf(series);
  if (!done.includes(id)) savePrefs({ [series.kept]: [...done, id].join(',') });
}

// ----------------------------------------------------------------------------
let seen = null; // what the step to do remembers

// The same for the page, to mark what is left of the step.
export const stepSeen = () => seen;

// Show the page `lesson`, or close the card: null. A puzzle to solve starts
// with nothing filtered or selected, so that its steps lead there.
export function showLesson(lesson) {
  seen = null;
  const page = { lesson, lesson_marked: false, lesson_answer: null };
  const puzzle = PUZZLES.some(({ id }) => id === lesson) && !puzzlesDone().includes(lesson);
  if (!puzzle) return store.setState(page);
  const { [lesson]: _, ...lesson_steps } = store.getState().lesson_steps;
  setSelection({ selected_entity: null, selected_thread: null }, {
    ...page, lesson_steps, filter: NO_FILTER, words: '', shown_topic: null,
  });
}

// The answer `n` of the puzzle shown; the right one solves it.
export function answerPuzzle(n, right) {
  store.setState({ lesson_answer: n });
  if (right) finish(store.getState().lesson);
}

// The pages after and before `lesson`.
const beside = (lesson, by) => {
  const { pages } = seriesOf(lesson);
  return pages[pages.indexOf(lesson) + by];
};
export const lessonAfter = lesson => beside(lesson, 1);
export const lessonBefore = lesson => beside(lesson, -1);

// Open the lessons: the first page while none is done, then the first one
// left; once all are done they start over.
export function openLessons() {
  const done = lessonsDone();
  const left = LESSONS.find(({ id }) => !done.includes(id));
  if (!left) startLessons();
  else showLesson(done.length ? left.id : START);
}

// Start over at the first page, whatever was done before.
export function startLessons() {
  if (lessonsDone().length) savePrefs({ lessons_done: '' });
  store.setState({ lesson_steps: {} });
  showLesson(START);
}

// Open the puzzles as the lessons are, but solved they stay: their last page.
export function openPuzzles() {
  const done = puzzlesDone();
  const left = PUZZLES.find(({ id }) => !done.includes(id));
  showLesson(!left ? PUZZLES_END : done.length ? left.id : PUZZLES_START);
}

// None is solved any more, as the sample starts over.
export function forgetPuzzles() {
  savePrefs({ puzzles_done: '' });
  const { lesson } = store.getState();
  if (isPuzzle(lesson)) showLesson(PUZZLES_START);
}

// ----------------------------------------------------------------------------
// Tick what is done by now of the lesson shown, a step that was already
// true too. Nothing counts while the vault is read. A puzzle's Show me
// goes on to its next step.
export function look() {
  const state = store.getState();
  const lesson = itemOf(state.lesson);
  if (state.vault_state !== 'open') seen = null;
  if (state.vault_state !== 'open' || !lesson) return;
  const before = stepsDone(lesson.id);
  let n = before;
  for (; n < lesson.steps.length; n++) {
    const step = lesson.steps[n];
    seen = step.seen?.(state, seen) ?? null;
    if (!step.done(state, seen)) break;
    seen = null;
  }
  if (n === before) return;
  store.setState({ lesson_steps: { ...state.lesson_steps, [lesson.id]: n }, lesson_marked: isPuzzle(lesson.id) && state.lesson_marked });
  if (n === lesson.steps.length) finish(lesson.id);
}
