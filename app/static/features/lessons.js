// The lessons' card (ui.md#lessons), at the bottom left of the main view:
// how Avelor works, on the user's own papers. It notices by itself when a
// step is done (`look`, model/lessons.js); Show me marks where the next one
// is done, and presses nothing. What a control is called comes from its own
// text, so a lesson can't name it wrongly. In the sample vault it has the
// puzzles (ui.md#puzzles, puzzles.js), whose steps show only after Show me.
// The introduction to the window comes before both.

import { $, newEl, oncePerFrame, placeChildren, setAria, titled } from '../core/dom.js';
import { registerAction, runAction, shortcutHint } from '../core/actions.js';
import { t } from '../core/text.js';
import { cameIn, entities, topicsInOrder, vaultSettings } from '../model/entities.js';
import { lensFollows } from '../model/filter.js';
import {
  END, LESSONS, LESSONS_START, PUZZLES_END, PUZZLES_START, START, TOUR, answerPuzzle, isPuzzle, leadsToPuzzles, lessonAfter, lessonBefore,
  lessonsDone, look, openLessons, openPuzzles, puzzlesDone, showLesson, stepsDone,
} from '../model/lessons.js';
import { PUZZLES, canSolve } from '../model/puzzles.js';
import { canRun, savePrefs, store, vaultOpen } from '../model/state.js';
import { iconEl } from '../ui/icons.js';
import { closeVaultArea } from '../ui/page.js';
import { informActions } from '../ui/statusbar.js';
import { holdsSomething } from './dashboard/setup.js';
import { inVaultPanel, lensTab } from './places.js';
import { PUZZLE_TEXTS } from './puzzles.js';
import { aiModelOf } from './workspace/models.js';

const inDocuments = (shown, el) => (shown ? el() : lensTab('documents'));

// On a line too short for them, what the filter bar's chips and "+" collapse into.
const inFilterBar = el => ($('filter-bar').hasAttribute('data-folded') ? $('filter-folded-btn') : el);
const sourceX = () => inFilterBar(document.querySelector('#filter-chips [data-focus-key^="sources:"]'));

// The title of the new entry whose card shows, else New.
const newTitle = ({ selected_new }) => (selected_new && document.querySelector('#panel-new-view .doc-title')) || $('new-item');

function topicRow() {
  const first = topicsInOrder().find(({ archived }) => !archived);
  return inVaultPanel([...document.querySelectorAll('#topics .nav-item--topic')].find(el => el.dataset.id === first?.id));
}

// The scans whose text nobody has read, which the words can't find: none, or
// how many, and with a model to read them also what changes it.
function unreadScans() {
  let n = 0;
  for (const { unread } of entities.values()) if (unread) n++;
  if (!n) return [];
  const readable = !aiModelOf(vaultSettings().reading.model ?? null).problem;
  return [t('lessons.find.unread', { n }), ...(readable ? [t('lessons.find.unread_ai', { button: t('card.read_text') })] : [])];
}

// A lesson's texts; of each step what to do, and where (`at`), for Show me;
// `after`: what one sees then. A `text` that changes with the vault is a
// function.
const TEXTS = {
  sources: {
    name: t('sidebar.sources'), title: t('lessons.sources.title'), text: t('lessons.sources.text'),
    steps: [
      { text: t('lessons.sources.pick', { sources: t('sidebar.sources') }), at: () => inDocuments(lensFollows('sources'), () => inFilterBar($('filter-add-btn'))) },
      { text: t('lessons.sources.all'), at: sourceX },
    ],
    after: t('lessons.sources.after', { source: t('sidebar.add_source') }),
  },
  topics: {
    name: t('sidebar.topics'), title: t('lessons.topics.title'), text: t('lessons.topics.text'),
    steps: [
      { text: t('lessons.topics.make', { topics: t('sidebar.topics') }), at: () => $('add-topic-btn') },
      { text: t('lessons.topics.drag', { lens: t('lens.documents') }), at: ({ selected_lens }) => inDocuments(selected_lens === 'documents', topicRow) },
    ],
    after: t('lessons.topics.after'),
  },
  lenses: {
    name: t('shell.lenses'), title: t('lessons.lenses.title'), text: t('lessons.lenses.text'),
    steps: [{ text: t('lessons.lenses.pick', { lens: t('lens.timeline') }), at: () => lensTab('timeline') }],
    after: t('lessons.lenses.after'),
  },
  find: {
    name: t('lessons.find'), title: t('lessons.find.title'), text: () => [t('lessons.find.text', { box: t('words.placeholder') }), ...unreadScans()].join(' '),
    steps: [
      { text: t('lessons.find.type', { box: t('words.placeholder') }), at: () => inDocuments(lensFollows('words'), () => $('words-box')) },
      { text: t('lessons.find.clear'), at: () => $('words-clear') },
    ],
    after: t('lessons.find.after', { key: shortcutHint('words.focus') }),
  },
  write: {
    name: t('lessons.write'), title: t('lessons.write.title'), text: t('lessons.write.text', { button: t('sidebar.new') }),
    steps: [
      { text: t('lessons.write.make', { button: t('sidebar.new'), one: t('kind.document'), other: t('kind.task') }), at: () => $('new-item') },
      { text: t('lessons.write.title_it'), at: newTitle },
    ],
    after: t('lessons.write.after'),
  },
  import: {
    name: t('sidebar.import'), title: t('lessons.import.title'), text: t('lessons.import.text', { button: t('sidebar.import') }),
    steps: [{ text: t('lessons.import.pick', { button: t('sidebar.import'), file: t('import.file') }), at: () => $('import-item') }],
    after: t('lessons.import.after', { source: t('sidebar.add_source') }),
  },
};

// ----------------------------------------------------------------------------
// The introduction's pages: the window's parts, then each of them closer.
// `areas` are framed in the window and named by a pill, numbered in their
// order: what Avelor calls it, what it is for, where it is now (`box`), and
// where the pill goes (`pill`: in the middle of the frame, else below or
// beside it).
const boxOf = el => el.getBoundingClientRect();

// What is between the vault panel and the side panel, from `top` down.
function mainBox(top) {
  const { left, right, bottom } = boxOf($('main'));
  return { left, top, right: Math.min(right, boxOf($('panel')).left), bottom };
}

// The elements from `first` to `last` of the vault panel's list, as far as
// they aren't scrolled away.
function listBox(first, last) {
  const list = boxOf(first.parentElement);
  let [top, bottom] = [boxOf(first).top, 0];
  for (let el = first; el; el = el === last ? null : el.nextElementSibling) bottom = Math.max(bottom, boxOf(el).bottom);
  top = Math.max(top, list.top);
  bottom = Math.min(bottom, list.bottom);
  return { left: list.left, top, right: list.right, bottom };
}

// The section of the vault panel that `el` is in, with its name.
function sectionBox(el) {
  let first = el;
  while (!first.matches('.nav-section')) first = first.previousElementSibling;
  let last = first;
  while (last.nextElementSibling && !last.nextElementSibling.matches('.nav-section')) last = last.nextElementSibling;
  return listBox(first, last);
}

// The side panel, or what opens it.
const panelClosed = () => store.getState().panel_size === 'closed';
const detailsArea = {
  name: t('lessons.details'), text: t('lessons.details_text'),
  box: () => boxOf(panelClosed() ? $('panel-open-btn') : $('panel')), pill: () => (panelClosed() ? 'end' : 'middle'),
};

const PARTS = {
  [START]: {
    title: t('lessons.start'), text: t('lessons.start_text'),
    areas: [
      { name: t('shell.vault_panel'), text: t('lessons.vault_panel_text'), box: () => boxOf($('sidebar')) },
      { name: t('shell.lenses'), text: t('lessons.lenses_text'), box: () => mainBox(0) },
      detailsArea,
    ],
  },
  vault_panel: {
    title: t('shell.vault_panel'), text: t('lessons.vault_panel.text', { topics: t('sidebar.topics') }),
    areas: [
      { name: [t('sidebar.new'), t('sidebar.import')].join(', '), text: t('lessons.vault_panel.add'), box: () => listBox($('new-item'), $('import-item')), pill: () => 'beside' },
      { name: t('sidebar.topics'), text: t('lessons.vault_panel.topics'), box: () => sectionBox($('topics')), pill: () => 'beside' },
      { name: t('sidebar.sources'), text: t('lessons.vault_panel.sources'), box: () => sectionBox($('sources')), pill: () => 'beside' },
      { name: t('sidebar.workspace'), text: t('lessons.vault_panel.workspace'), box: () => sectionBox($('settings-item')), pill: () => 'beside' },
    ],
  },
  main_view: {
    title: t('lessons.main_view'), text: t('lessons.main_view.text'),
    areas: [
      { name: t('shell.lenses'), text: t('lessons.main_view.lenses'), box: () => ({ ...mainBox(0), bottom: boxOf($('main')).top }), pill: () => 'end' },
      { name: t('lessons.filter_bar'), text: t('lessons.filter_bar_text'), box: () => boxOf($('filter-bar')), pill: () => 'below' },
      { name: t('lessons.lens_area'), text: t('lessons.lens_area_text'), box: () => mainBox(boxOf($('filter-bar')).bottom) },
    ],
  },
  side_panel: {
    title: t('shell.panel'), text: t('lessons.side_panel.text'),
    areas: [
      detailsArea,
      { name: t('lessons.side_panel.wide'), text: t('lessons.side_panel.wide_text'), box: () => boxOf($('doc-expand-btn')), pill: () => 'beside', hidden: panelClosed },
    ],
  },
};

// ----------------------------------------------------------------------------
// The card, built once and filled: a button that stays keeps the focus.
const cardEl = $('lesson');
const overEl = newEl('span');
const titleEl = newEl('div', 'subtitle');
const textEl = newEl('p', 'lesson__text');
const stepsEl = newEl('ol', 'lesson__steps');
const answersEl = newEl('div', 'lesson__answers');
const afterEl = newEl('p', 'lesson__after');
afterEl.setAttribute('aria-live', 'polite');
const dotsEl = newEl('div', 'lesson__dots');

let pressed = {}; // what the buttons do on the page shown
const backBtn = button('btn btn--ghost lesson__back', () => pressed.back());
backBtn.textContent = t('history.back');
const asideBtn = button('btn', () => pressed.aside());
const nextBtn = button('btn', () => pressed.next());

function dotOf(id, text) {
  const dot = button('lesson__dot', () => showLesson(id));
  titled(dot, text);
  return dot;
}
const lessonDots = LESSONS.map(({ id }, i) => dotOf(id, t('lessons.dot', { n: i + 1, name: TEXTS[id].name })));
const puzzleDots = PUZZLES.map(({ id }, i) => dotOf(id, t('puzzles.dot', { n: i + 1, name: PUZZLE_TEXTS[id].name })));

// `dots`, those `done` filled and the one at `i` marked.
function fillDots(dots, done, i) {
  dots.forEach((dot, at) => {
    dot.toggleAttribute('data-done', done[at]);
    if (at === i) dot.setAttribute('aria-current', 'step');
    else dot.removeAttribute('aria-current');
  });
  return dots;
}

function button(className, run) {
  const el = newEl('button', className);
  el.type = 'button';
  el.addEventListener('click', run);
  return el;
}

const closeBtn = button('tool', () => close());
titled(closeBtn, t('lessons.close', { help: t('settings.help') }));
closeBtn.append(iconEl('#i-dismiss'));
const topEl = newEl('div', 'lesson__top label');
topEl.append(overEl, closeBtn);
const bodyEl = newEl('div', 'lesson__body');
bodyEl.append(titleEl, textEl, stepsEl, afterEl, answersEl);
const footEl = newEl('div', 'lesson__foot');
footEl.append(backBtn, asideBtn, dotsEl, nextBtn);
cardEl.append(topEl, bodyEl, footEl);

// A frame with its pill for every area of a page, made when it is first shown.
const areasEl = newEl('div', 'areas');
areasEl.hidden = true;
cardEl.closest('.shell').append(areasEl);
const frames = {}; // page -> its areas' frames

function areaEl({ name, text }, i) {
  const el = newEl('div', 'area');
  const pill = newEl('div', 'area__pill');
  const words = newEl('div');
  words.append(newEl('div', 'area__name label', name), newEl('div', 'area__text', text));
  pill.append(newEl('span', 'area__n', String(i + 1)), words);
  el.append(pill);
  return el;
}

// Frame the areas of `page`, none: null. Then their layer goes too: an empty
// one can keep its last picture on the screen (WebKitGTK).
function frame(page) {
  areasEl.hidden = !page;
  if (!page) {
    areasEl.replaceChildren();
    return;
  }
  const { areas } = PARTS[page];
  frames[page] ??= areas.map(areaEl);
  placeChildren(areasEl, frames[page]);
  areas.forEach(({ box, pill, hidden }, i) => {
    const el = frames[page][i];
    const { left, top, right, bottom } = box();
    el.hidden = Boolean(hidden?.()) || bottom <= top;
    el.dataset.pill = pill?.() ?? 'middle';
    Object.assign(el.style, { left: `${left}px`, top: `${top}px`, width: `${right - left}px`, height: `${bottom - top}px` });
  });
  const shown = frames[page].filter(el => !el.hidden);
  placeBeside(shown.filter(el => el.dataset.pill === 'beside'));
  placeBelow(shown.filter(el => !['middle', 'beside'].includes(el.dataset.pill)));
}

// The pills below their frames: one that would cover another goes below it.
function placeBelow(els) {
  const placed = [];
  for (const el of els) {
    const pill = el.firstChild;
    pill.style.top = '';
    const { left, right, top, bottom } = boxOf(pill);
    const under = placed.filter(box => box.left < right && left < box.right && box.top < bottom && top < box.bottom);
    if (under.length) pill.style.top = `${Math.max(...under.map(box => box.bottom)) + 6 - boxOf(el).top - el.clientTop}px`;
    placed.push(boxOf(pill));
  }
}

// The pills beside their frames: as high as these, but above the card and
// clear of each other.
function placeBeside(els) {
  let end = boxOf(cardEl).top;
  for (const el of [...els].reverse()) {
    const { top, height } = boxOf(el);
    const pill = el.firstChild;
    const at = Math.max(4, Math.min(top + (height - pill.offsetHeight) / 2, end - 6 - pill.offsetHeight));
    pill.style.top = `${at - top - el.clientTop}px`;
    end = at;
  }
}

// ----------------------------------------------------------------------------
let byItself = false; // the lessons opened by themselves

// The lessons open by themselves once, with the first papers that came into
// the user's own vault.
function openFirst() {
  const { prefs, vault_state, sample, lesson, asking, starting } = store.getState();
  if (prefs.lessons_seen === 'yes' || vault_state !== 'open' || sample || lesson !== null || asking || starting) return;
  if (lessonsDone().length || !cameIn()) return;
  byItself = true;
  openLessons();
}

// The card as the page is now, after the frame's renders: a mark goes on what
// they drew.
const draw = oncePerFrame(() => setTimeout(() => {
  openFirst();
  look();
  const { lesson, lesson_marked, vault_state, vault_expanded, panel_size } = store.getState();
  const open = lesson !== null && vaultOpen();
  const empty = vault_state === 'open' && !holdsSomething() && !isPuzzle(lesson);
  cardEl.hidden = !open;
  if (open) fill(empty ? emptyPage() : pageOf(lesson));
  const covered = vault_expanded || panel_size === 'expanded';
  const seen = open && !empty && !covered;
  frame(seen && PARTS[lesson] ? lesson : null);
  if (seen) keepSeen(lesson);
  mark(open && !empty && lesson_marked ? uncovered(placesOf(lesson)) : []);
}));

// The introduction was seen; and the lessons, by any page of theirs in the
// user's own vault or the introduction to them.
function keepSeen(lesson) {
  const { prefs, sample } = store.getState();
  if (PARTS[lesson] && prefs.intro_seen !== 'yes') savePrefs({ intro_seen: 'yes' });
  if (!sample && prefs.lessons_seen !== 'yes') savePrefs({ lessons_seen: 'yes' });
}

function pageOf(lesson) {
  if (PARTS[lesson]) return partPage(lesson);
  if (lesson === LESSONS_START) return lessonsStart();
  if (lesson === END) return endPage();
  if (lesson === PUZZLES_START) return puzzlesStart();
  if (lesson === PUZZLES_END) return puzzlesEnd();
  return isPuzzle(lesson) ? puzzlePage(lesson) : lessonPage(lesson);
}

function fill({ over = t('lessons.name'), title, text, steps = [], after = '', answers = [], back, aside, next, dots = null }) {
  cardEl.classList.toggle('lesson--short', !dots);
  overEl.textContent = over;
  titleEl.textContent = title;
  textEl.textContent = text;
  textEl.hidden = !text;
  placeChildren(stepsEl, steps);
  stepsEl.hidden = !steps.length;
  if (afterEl.textContent !== after) afterEl.textContent = after;
  placeChildren(answersEl, answers);
  answersEl.hidden = !answers.length;
  dotsEl.hidden = !dots;
  if (dots) placeChildren(dotsEl, dots);
  pressed = { back, aside: aside?.run, next: next.run };
  const leaving = !back && backBtn === document.activeElement;
  backBtn.hidden = !back;
  asideBtn.hidden = !aside;
  asideBtn.textContent = aside?.label ?? '';
  asideBtn.className = aside?.quiet ? 'btn btn--ghost' : 'btn';
  setAria(asideBtn, 'aria-disabled', aside?.off);
  setAria(asideBtn, 'aria-pressed', aside?.on);
  nextBtn.textContent = next.label;
  nextBtn.className = next.quiet ? 'btn btn--ghost' : 'btn btn--primary';
  if (leaving) nextBtn.focus({ preventScroll: true });
}

// Who didn't open the lessons is told where they are, unless all are done.
function close() {
  const tell = byItself && store.getState().lesson !== END && lessonsDone().length < LESSONS.length;
  byItself = false;
  showLesson(null);
  if (tell) informActions(t('lessons.later', { help: t('settings.help') }), []);
}
const notNow = { label: t('lessons.not_now'), quiet: true, run: close };
const backFrom = page => () => showLesson(lessonBefore(page));

const emptyPage = () => ({
  title: t('lessons.empty'), text: t('lessons.empty_text'), aside: { label: t('sample.name'), run: () => runAction('sample.open') },
  next: { label: t('import.files'), run: () => canRun('import_files') && runAction('import.files') },
});
const partPage = page => ({
  over: t('lessons.part', { n: TOUR.indexOf(page) + 1, total: TOUR.length }), title: PARTS[page].title, text: PARTS[page].text,
  ...(page === START ? { aside: notNow } : { back: backFrom(page) }),
  next: { label: page === START ? t('lessons.begin') : t('lessons.next'), run: () => showLesson(lessonAfter(page)) },
});
const lessonsStart = () => ({
  title: t('lessons.try'), text: t('lessons.try_text', { n: LESSONS.length }), back: backFrom(LESSONS_START), aside: notNow,
  next: { label: t('lessons.first'), run: () => showLesson(LESSONS[0].id) },
});
const endPage = () => ({
  title: t('lessons.end'), text: t('lessons.end_text', { help: t('settings.help') }),
  next: { label: t('lessons.done'), run: close },
});

const stepEls = {}; // lesson id -> its steps' elements

function lessonPage(id) {
  const { name, title, text, steps, after } = TEXTS[id];
  const i = LESSONS.findIndex(lesson => lesson.id === id);
  const n = stepsDone(id);
  const all = n === steps.length;
  const done = lessonsDone();
  const dots = fillDots(lessonDots, LESSONS.map(lesson => done.includes(lesson.id)), i);
  stepEls[id] ??= steps.map(stepEl);
  stepEls[id].forEach((step, at) => fillStep(step, at < n));
  return {
    over: t('lessons.over', { n: i + 1, total: LESSONS.length, name }), title, text: typeof text === 'function' ? text() : text,
    steps: stepEls[id].map(({ el }) => el), after: all ? after : '', dots,
    aside: { label: t('lessons.show'), off: all, on: store.getState().lesson_marked, run: () => !all && store.setState({ lesson_marked: true }) },
    next: {
      label: !all ? t('lessons.skip') : i + 1 < LESSONS.length ? t('lessons.next') : t('lessons.finish'), quiet: !all,
      run: () => showLesson(lessonAfter(id)),
    },
  };
}

// ----------------------------------------------------------------------------
// The puzzles' pages.
const lookAround = { label: t('puzzles.look'), quiet: true, run: close };

const puzzlesStart = () => ({
  over: t('sample.name'), title: t('puzzles.start'), text: t('puzzles.start_text', { n: PUZZLES.length }), back: backFrom(PUZZLES_START),
  aside: lookAround,
  next: { label: t('puzzles.first'), run: () => showLesson(PUZZLES[0].id) },
});

function puzzlesEnd() {
  const all = puzzlesDone().length === PUZZLES.length;
  const back = store.getState().sample?.back;
  return {
    over: t('sample.name'), title: all ? t('puzzles.end_all') : t('puzzles.end'), text: t('puzzles.end_text'), aside: lookAround,
    next: { label: back ? t('sample.back') : t('sample.own'), run: () => runAction(back ? 'sample.back' : 'vault.new') },
  };
}

const answerEls = {}; // puzzle id -> its answers' buttons

// Solved, a puzzle says what there was to see; its steps show after Show me,
// those done and the next.
function puzzlePage(id) {
  const { name, title, text, steps, answers = [], after } = PUZZLE_TEXTS[id];
  const { lesson_marked, lesson_answer } = store.getState();
  const i = PUZZLES.findIndex(puzzle => puzzle.id === id);
  const solved = puzzlesDone();
  const done = solved.includes(id);
  const page = {
    over: t('puzzles.over', { n: i + 1, total: PUZZLES.length, name }), title,
    dots: fillDots(puzzleDots, PUZZLES.map(puzzle => solved.includes(puzzle.id)), i),
    next: {
      label: !done ? t('lessons.skip') : i + 1 < PUZZLES.length ? t('lessons.next') : t('lessons.finish'), quiet: !done,
      run: () => showLesson(lessonAfter(id)),
    },
  };
  if (done) {
    const right = answers.find(({ why }) => !why)?.text ?? t('puzzles.found');
    return { ...page, text: '', after: t('puzzles.solved', { answer: right, after: after() }) };
  }
  if (!canSolve(id)) {
    return { ...page, text: t('puzzles.missing'), aside: { label: t('sample.restart'), run: () => runAction('sample.restart') } };
  }
  const n = stepsDone(id);
  stepEls[id] ??= steps.map(step => stepEl({ text: step.text() }));
  stepEls[id].forEach((step, at) => fillStep(step, at < n));
  answerEls[id] ??= answers.map(({ text: answer, why }, at) => {
    const el = button('btn', () => answerPuzzle(at, !why));
    el.textContent = answer;
    return el;
  });
  answerEls[id].forEach((el, at) => setAria(el, 'aria-pressed', at === lesson_answer));
  return {
    ...page, text: text(), steps: lesson_marked ? stepEls[id].slice(0, n + 1).map(({ el }) => el) : [], answers: answerEls[id],
    after: answers[lesson_answer]?.why ? t('puzzles.not_quite', { why: answers[lesson_answer].why }) : '',
    aside: { label: t('lessons.show'), on: lesson_marked, run: () => store.setState({ lesson_marked: !lesson_marked }) },
  };
}

function stepEl({ text }) {
  const el = newEl('li');
  const tick = newEl('span', 'lesson__tick');
  tick.setAttribute('role', 'img');
  el.append(tick, newEl('span', '', text));
  return { el, tick, done: null };
}

function fillStep(step, done) {
  if (step.done === done) return;
  step.done = done;
  step.el.toggleAttribute('data-done', done);
  step.tick.setAttribute('aria-label', done ? t('setup.done') : t('lessons.to_do'));
  step.tick.replaceChildren(...(done ? [iconEl('#i-checkmark')] : []));
}

// ----------------------------------------------------------------------------
// Show me: where the next step of `lesson` is done, one place or more.
function placesOf(lesson) {
  if (isPuzzle(lesson) && !canSolve(lesson)) return [];
  const step = (TEXTS[lesson] ?? PUZZLE_TEXTS[lesson])?.steps[stepsDone(lesson)];
  return [step?.at(store.getState())].flat().filter(Boolean);
}

// The side panel lies over the main view: what it covers of `places` is
// marked by its x.
function uncovered(places) {
  const covers = el => !panelClosed() && $('main').contains(el) && boxOf(el).right > boxOf($('panel')).left;
  return places.some(covers) ? [$('doc-close-btn')] : places;
}

let marked = [];

function mark(els) {
  if (els.length === marked.length && els.every((el, i) => el === marked[i])) return;
  for (const el of marked) el.classList.remove('is-marked');
  marked = els;
  for (const el of els) el.classList.add('is-marked');
  els[0]?.scrollIntoView({ block: 'nearest' });
}

// ----------------------------------------------------------------------------
store.subscribe(state => state, draw);
// what folds a part of the page away, or has no room for it
for (const event of ['click', 'resize']) window.addEventListener(event, draw);
// what moves an area
$('new-item').parentElement.addEventListener('scroll', draw);
new ResizeObserver(draw).observe($('filter-bar'));

// The sample's puzzles open by themselves at the first visit, and go with it,
// the introduction to them too.
store.subscribe([state => state.sample !== null, state => state.vault_state], ([inSample, vault_state]) => {
  const { lesson, prefs } = store.getState();
  if (!inSample && leadsToPuzzles(lesson)) showLesson(null);
  if (!inSample || vault_state !== 'open' || prefs.puzzles_seen === 'yes') return;
  savePrefs({ puzzles_seen: 'yes' });
  byItself = false;
  openPuzzles();
});

// What covers the card, a vault page or the panel at full width, gives way.
function openCard(open) {
  byItself = false;
  closeVaultArea();
  if (store.getState().panel_size === 'expanded') store.setState({ panel_size: 'normal' });
  open();
  cardEl.hidden = false; // or the button takes no focus
  nextBtn.focus({ preventScroll: true });
}
registerAction({
  id: 'help.puzzles', group: 'help', title: t('puzzles.name'), icon: '#i-book-open', also: t('puzzles.also'),
  when: () => store.getState().sample !== null, run: () => openCard(openPuzzles),
});
registerAction({
  id: 'help.lessons', group: 'help', title: t('lessons.name'), icon: '#i-book-open', also: t('lessons.also'),
  when: vaultOpen,
  run: () => openCard(openLessons),
});
