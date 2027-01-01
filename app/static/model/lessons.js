// The lessons (ui.md#lessons): what each asks for, step by step, and how far
// the user is. No step is ticked by hand: the page's state says that one is
// done (`look`), in their order. Which lessons are done is kept (the
// `lessons_done` preference); a step done is for this run only.

import { entities, ownTitleOf, sourceKeyOf, topics, topicsOf } from './entities.js';
import { savePrefs, store } from './state.js';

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
const PAGES = [...TOUR, ...LESSONS.map(({ id }) => id), END];

const lessonOf = id => LESSONS.find(lesson => lesson.id === id);

// The ids of the lessons done, in their order.
export function lessonsDone() {
  const ids = (store.getState().prefs.lessons_done ?? '').split(',');
  return LESSONS.map(({ id }) => id).filter(id => ids.includes(id));
}

// How many steps of the lesson `id` are done.
export const stepsDone = id => (lessonsDone().includes(id) ? lessonOf(id).steps.length : store.getState().lesson_steps[id] ?? 0);

// ----------------------------------------------------------------------------
let seen = null; // what the step to do remembers

// Show the page `lesson`, or close the card: null.
export function showLesson(lesson) {
  seen = null;
  store.setState({ lesson, lesson_marked: false });
}

// The pages after and before `lesson`.
export const lessonAfter = lesson => PAGES[PAGES.indexOf(lesson) + 1];
export const lessonBefore = lesson => PAGES[PAGES.indexOf(lesson) - 1];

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

// ----------------------------------------------------------------------------
// Tick what is done by now of the lesson shown, a step that was already
// true too. Nothing counts while the vault is read.
export function look() {
  const state = store.getState();
  const lesson = lessonOf(state.lesson);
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
  store.setState({ lesson_steps: { ...state.lesson_steps, [lesson.id]: n }, lesson_marked: false });
  if (n === lesson.steps.length) savePrefs({ lessons_done: [...lessonsDone(), lesson.id].join(',') });
}
