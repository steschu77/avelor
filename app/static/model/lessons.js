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

// The introduction's pages (`lesson`): the window as a whole, then each of
// its parts.
export const START = 'start';
export const TOUR = [START, 'vault_panel', 'main_view', 'side_panel'];

// The lessons' first and last page, and the puzzles'.
export const LESSONS_START = 'lessons';
export const END = 'end';
export const PUZZLES_START = 'puzzles';
export const PUZZLES_END = 'puzzles_end';

// The series the card shows, each with its pages in their order and the
// preference that keeps which of its `items` are done. The introduction comes
// before either of the others.
const SERIES = [
  { items: [], pages: TOUR },
  { items: LESSONS, kept: 'lessons_done', pages: [LESSONS_START, ...LESSONS.map(({ id }) => id), END] },
  { items: PUZZLES, kept: 'puzzles_done', pages: [PUZZLES_START, ...PUZZLES.map(({ id }) => id), PUZZLES_END] },
];
const [INTRO, OF_LESSONS, OF_PUZZLES] = SERIES;
const seriesOf = page => SERIES.find(({ pages }) => pages.includes(page));
const itemOf = id => seriesOf(id)?.items.find(item => item.id === id);

// Whether the page `lesson` is one of the puzzles'.
export const isPuzzle = lesson => OF_PUZZLES.pages.includes(lesson);

let introduced = OF_LESSONS; // the series the introduction leads to

// The same, or the introduction to them.
export const leadsToPuzzles = lesson => isPuzzle(lesson) || (TOUR.includes(lesson) && introduced === OF_PUZZLES);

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
  const series = seriesOf(lesson);
  if (series && series !== INTRO) introduced = series;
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

// The pages after and before `lesson`: after the introduction the series it
// leads to, before a series the introduction.
const beside = (lesson, by) => {
  const { pages } = seriesOf(lesson);
  return pages[pages.indexOf(lesson) + by];
};
export const lessonAfter = lesson => beside(lesson, 1) ?? introduced.pages[0];
export const lessonBefore = lesson => beside(lesson, -1) ?? TOUR.at(-1);

// Open `series` at the first of its items left; while none is done at its
// first page, which the introduction comes before until it was seen once.
function openSeries(series) {
  const done = doneOf(series);
  if (done.length) showLesson(series.items.find(({ id }) => !done.includes(id)).id);
  else if (store.getState().prefs.intro_seen === 'yes') showLesson(series.pages[0]);
  else introduce(series);
}

function introduce(series) {
  introduced = series;
  showLesson(START);
}

// Open the lessons; once all are done they start over.
export function openLessons() {
  if (lessonsDone().length === LESSONS.length) forgetLessons();
  openSeries(OF_LESSONS);
}

// Start over with the introduction, whatever was done before.
export function startLessons() {
  forgetLessons();
  introduce(OF_LESSONS);
}

function forgetLessons() {
  if (lessonsDone().length) savePrefs({ lessons_done: '' });
  store.setState({ lesson_steps: {} });
}

// Open the puzzles; once all are solved they stay so, at their last page.
export function openPuzzles() {
  if (puzzlesDone().length === PUZZLES.length) showLesson(PUZZLES_END);
  else openSeries(OF_PUZZLES);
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
