// The lessons' card (ui.md#lessons), at the bottom left of the main view:
// how Avelor works, on the user's own papers. It notices by itself when a
// step is done (`look`, model/lessons.js); Show me marks where the next one
// is done, and presses nothing. What a control is called comes from its own
// text, so a lesson can't name it wrongly.

import { $, newEl, oncePerFrame, placeChildren, setAria, titled } from '../core/dom.js';
import { registerAction, runAction, shortcutHint } from '../core/actions.js';
import { t } from '../core/text.js';
import { topicsInOrder } from '../model/entities.js';
import { lensFollows } from '../model/filter.js';
import { END, LESSONS, START, lessonAfter, lessonsDone, look, openLessons, showLesson, stepsDone } from '../model/lessons.js';
import { canRun, store, vaultOpen } from '../model/state.js';
import { iconEl } from '../ui/icons.js';
import { closeVaultArea } from '../ui/page.js';
import { holdsSomething } from './dashboard/setup.js';

const lensTab = lens => document.querySelector(`#lens-tabs [data-lens="${lens}"]`);
const inDocuments = (shown, el) => (shown ? el() : lensTab('documents'));

// On a line too short for them, what the filter bar's chips and "+" collapse into.
const inFilterBar = el => ($('filter-bar').hasAttribute('data-folded') ? $('filter-folded-btn') : el);
const sourceX = () => inFilterBar(document.querySelector('#filter-chips [data-focus-key^="sources:"]'));

// `el` of the vault panel; while its section is folded, the section's name.
function inVaultPanel(el) {
  let part = el?.closest('.sidebar__scroll > *');
  if (!part?.hidden) return el;
  while (part && !part.matches('.nav-section')) part = part.previousElementSibling;
  return part;
}

// The title of the new entry whose card shows, else New.
const newTitle = ({ selected_new }) => (selected_new && document.querySelector('#panel-new-view .doc-title')) || $('new-item');

function topicRow() {
  const first = topicsInOrder().find(({ archived }) => !archived);
  return inVaultPanel([...document.querySelectorAll('#topics .nav-item--topic')].find(el => el.dataset.id === first?.id));
}

// A lesson's texts; of each step what to do, and where (`at`), for Show me;
// `after`: what one sees then.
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
    name: t('lessons.find'), title: t('lessons.find.title'), text: t('lessons.find.text', { box: t('words.placeholder') }),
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
// The card, built once and filled: a button that stays keeps the focus.
const cardEl = $('lesson');
const overEl = newEl('span');
const titleEl = newEl('div', 'subtitle');
const textEl = newEl('p', 'lesson__text');
const stepsEl = newEl('ol', 'lesson__steps');
const afterEl = newEl('p', 'lesson__after');
afterEl.setAttribute('aria-live', 'polite');
const dotsEl = newEl('div', 'lesson__dots');

let pressed = {}; // what the two buttons do on the page shown
const asideBtn = button('btn', () => pressed.aside());
const nextBtn = button('btn', () => pressed.next());

const dots = LESSONS.map(({ id }, i) => {
  const { name } = TEXTS[id];
  const dot = button('lesson__dot', () => showLesson(id));
  titled(dot, t('lessons.dot', { n: i + 1, name }));
  dotsEl.append(dot);
  return dot;
});

function button(className, run) {
  const el = newEl('button', className);
  el.type = 'button';
  el.addEventListener('click', run);
  return el;
}

const closeBtn = button('tool', () => showLesson(null));
titled(closeBtn, t('lessons.close', { help: t('settings.help') }));
closeBtn.append(iconEl('#i-dismiss'));
const topEl = newEl('div', 'lesson__top label');
topEl.append(overEl, closeBtn);
const bodyEl = newEl('div', 'lesson__body');
bodyEl.append(titleEl, textEl, stepsEl, afterEl);
const footEl = newEl('div', 'lesson__foot');
footEl.append(asideBtn, dotsEl, nextBtn);
cardEl.append(topEl, bodyEl, footEl);

// The window's three parts, named on the first page.
const regions = [['left', t('lessons.part.left')], ['middle', t('lessons.part.middle')], ['right', t('lessons.part.right')]].map(([place, text], i) => {
  const el = newEl('div', 'region');
  el.dataset.place = place;
  el.hidden = true;
  const label = newEl('span', 'region__text');
  label.append(newEl('span', 'region__n', String(i + 1)), text);
  el.append(label);
  return el;
});
cardEl.closest('.shell').append(...regions);

// ----------------------------------------------------------------------------
// The card as the page is now, after the frame's renders: a mark goes on what
// they drew.
const draw = oncePerFrame(() => setTimeout(() => {
  look();
  const { lesson, lesson_marked, vault_state, vault_expanded, panel_size } = store.getState();
  const open = lesson !== null && vaultOpen();
  const empty = vault_state === 'open' && !holdsSomething();
  cardEl.hidden = !open;
  if (open) fill(empty ? emptyPage() : lesson === START ? startPage() : lesson === END ? endPage() : lessonPage(lesson));
  const covered = vault_expanded || panel_size === 'expanded';
  for (const el of regions) {
    el.hidden = !open || empty || covered || lesson !== START || (el.dataset.place === 'right' && panel_size === 'closed');
  }
  mark(open && !empty && lesson_marked ? placeOf(lesson) : null);
}));

function fill({ over = t('lessons.name'), title, text, steps = [], after = '', aside, next, dots: withDots = false }) {
  cardEl.classList.toggle('lesson--short', !withDots);
  overEl.textContent = over;
  titleEl.textContent = title;
  textEl.textContent = text;
  placeChildren(stepsEl, steps);
  stepsEl.hidden = !steps.length;
  if (afterEl.textContent !== after) afterEl.textContent = after;
  dotsEl.hidden = !withDots;
  pressed = { aside: aside?.run, next: next.run };
  asideBtn.hidden = !aside;
  asideBtn.textContent = aside?.label ?? '';
  asideBtn.className = aside?.quiet ? 'btn btn--ghost' : 'btn';
  setAria(asideBtn, 'aria-disabled', aside?.off);
  setAria(asideBtn, 'aria-pressed', aside?.on);
  nextBtn.textContent = next.label;
  nextBtn.className = next.quiet ? 'btn btn--ghost' : 'btn btn--primary';
}

const close = () => showLesson(null);
const notNow = { label: t('lessons.not_now'), quiet: true, run: close };

const emptyPage = () => ({
  title: t('lessons.empty'), text: t('lessons.empty_text'), aside: notNow,
  next: { label: t('import.files'), run: () => canRun('import_files') && runAction('import.files') },
});
const startPage = () => ({
  title: t('lessons.start'), text: t('lessons.start_text', { n: LESSONS.length }), aside: notNow,
  next: { label: t('lessons.begin'), run: () => showLesson(LESSONS[0].id) },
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
  dots.forEach((dot, at) => {
    dot.toggleAttribute('data-done', done.includes(LESSONS[at].id));
    if (at === i) dot.setAttribute('aria-current', 'step');
    else dot.removeAttribute('aria-current');
  });
  stepEls[id] ??= steps.map(stepEl);
  stepEls[id].forEach((step, at) => fillStep(step, at < n));
  return {
    over: t('lessons.over', { n: i + 1, total: LESSONS.length, name }), title, text,
    steps: stepEls[id].map(({ el }) => el), after: all ? after : '', dots: true,
    aside: { label: t('lessons.show'), off: all, on: store.getState().lesson_marked, run: () => !all && store.setState({ lesson_marked: true }) },
    next: {
      label: !all ? t('lessons.skip') : i + 1 < LESSONS.length ? t('lessons.next') : t('lessons.finish'), quiet: !all,
      run: () => showLesson(lessonAfter(id)),
    },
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
// Show me: where the next step of `lesson` is done.
const placeOf = lesson => TEXTS[lesson]?.steps[stepsDone(lesson)]?.at(store.getState()) ?? null;

let marked = null;

function mark(el) {
  if (el === marked) return;
  marked?.classList.remove('is-marked');
  marked = el;
  el?.classList.add('is-marked');
  el?.scrollIntoView({ block: 'nearest' });
}

// ----------------------------------------------------------------------------
store.subscribe(state => state, draw);
// what folds a part of the page away, or has no room for it
for (const event of ['click', 'resize']) window.addEventListener(event, draw);

// What covers the card, a vault page or the panel at full width, gives way.
registerAction({
  id: 'help.lessons', group: 'help', title: t('lessons.name'), icon: '#i-book-open', also: t('lessons.also'),
  when: vaultOpen,
  run: () => {
    closeVaultArea();
    if (store.getState().panel_size === 'expanded') store.setState({ panel_size: 'normal' });
    openLessons();
    cardEl.hidden = false; // or the button takes no focus
    nextBtn.focus({ preventScroll: true });
  },
});
