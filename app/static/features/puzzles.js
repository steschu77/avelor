// The puzzles' texts and places (ui.md#puzzles), for the lessons' card
// (lessons.js). What is typed and the names of entries are the sample's own,
// in English. Of a puzzle's `answers`, a wrong one has `why`: where to look.

import { $ } from '../core/dom.js';
import { t } from '../core/text.js';
import { topics } from '../model/entities.js';
import { stepSeen } from '../model/lessons.js';
import { ELEANOR, FAMILY, MONEY_PIT, MOVERS, MOVING_MONTH, REFUNDS, TITLE } from '../model/puzzles.js';
import { inLens, inVaultPanel, lensTab } from './places.js';

const row = id => document.querySelector(`.table__row[data-id="${id}"]`);
const topicRow = id => inVaultPanel([...document.querySelectorAll('#topics .nav-item--topic')].find(el => el.dataset.id === id));
const nameOf = id => topics.get(id)?.name ?? '';

// The day's chip of the first of the movers not opened yet.
function moversChip() {
  const id = MOVERS.find(mover => !stepSeen()?.includes(mover));
  return document.querySelector(`.cal__event[data-id="${id}"]`);
}

// The topic page's button, once the page shows.
function showInBank({ selected_lens, shown_topic }) {
  const shown = selected_lens === 'topics' && shown_topic === MONEY_PIT;
  return shown ? document.querySelector('#topic-page [data-focus-key="in-bank"]') : topicRow(MONEY_PIT);
}

// Eleanor's tile; while Done and gone is folded, its name.
const eleanorTile = () => document.querySelector(`#topic-tiles [data-topic="${ELEANOR}"]`) ?? document.querySelector('.topics__fold');

export const PUZZLE_TEXTS = {
  title: {
    name: t('lessons.find'), title: t('puzzles.title.title'), text: () => t('puzzles.title.text'),
    steps: [
      { text: () => t('puzzles.click', { what: t('lens.documents') }), at: () => lensTab('documents') },
      { text: () => t('puzzles.type', { words: 'title', box: t('words.placeholder') }), at: () => $('words-box') },
      { text: () => t('puzzles.title.open'), at: () => inLens('documents', () => row(TITLE)) },
    ],
    after: () => t('puzzles.title.after'),
  },
  deposit: {
    name: t('lens.bank'), title: t('puzzles.deposit.title'), text: () => t('puzzles.deposit.text'),
    steps: [
      { text: () => t('puzzles.deposit.topic', { topic: nameOf(MONEY_PIT) }), at: () => topicRow(MONEY_PIT) },
      { text: () => t('puzzles.deposit.bank', { button: t('topics.in_bank'), part: t('topics.money') }), at: showInBank },
      {
        text: () => t('puzzles.deposit.add'),
        at: () => inLens('bank', () => REFUNDS.map(id => document.querySelector(`.bank__row[data-transaction="${id}"]`))),
      },
    ],
    answers: [
      { text: '$375', why: t('puzzles.deposit.first') }, { text: '$775', why: t('puzzles.deposit.second') }, { text: '$1,150' },
    ],
    after: () => t('puzzles.deposit.after'),
  },
  movers: {
    name: t('lens.calendar'), title: t('puzzles.movers.title'), text: () => t('puzzles.movers.text'),
    steps: [
      {
        text: () => t('puzzles.movers.month', { lens: t('lens.calendar') }),
        at: ({ calendar_month }) => inLens('calendar', () => $(calendar_month < MOVING_MONTH ? 'cal-next' : 'cal-prev')),
      },
      { text: () => t('puzzles.movers.both'), at: () => inLens('calendar', moversChip) },
      {
        text: () => t('puzzles.movers.type', { words: 'movers are here', box: t('words.placeholder'), lens: t('lens.documents') }),
        at: ({ words }) => (/mover/i.test(words) ? lensTab('documents') : $('words-box')),
      },
      { text: () => t('puzzles.movers.chat', { chat: 'Yahnek HQ' }), at: () => inLens('documents', () => row(FAMILY)) },
      { text: () => t('puzzles.movers.read'), at: () => $('panel-doc-view') },
    ],
    answers: [{ text: t('puzzles.movers.seven') }, { text: t('puzzles.movers.eight'), why: t('puzzles.movers.wrong') }],
    after: () => t('puzzles.movers.after'),
  },
  shelby: {
    name: t('card.ask'), title: t('puzzles.shelby.title'), text: () => t('puzzles.shelby.text'),
    steps: [
      {
        text: () => t('puzzles.shelby.topic', { lens: t('lens.topics'), gone: t('topics.gone'), topic: nameOf(ELEANOR) }),
        at: () => inLens('topics', eleanorTile),
      },
      {
        text: () => t('puzzles.shelby.ask', { ask: t('card.ask') }),
        at: ({ shown_topic }) => inLens('topics', () => (shown_topic === ELEANOR ? $('topic-ask-btn') : eleanorTile())),
      },
      { text: () => t('puzzles.shelby.turn'), at: () => document.querySelector('#panel .chat__nav') },
    ],
    answers: [
      { text: t('puzzles.shelby.yes'), why: t('puzzles.shelby.again') }, { text: t('puzzles.shelby.no') },
      { text: t('puzzles.shelby.depends'), why: t('puzzles.shelby.tried') },
    ],
    after: () => t('puzzles.shelby.after', { ask: t('card.ask') }),
  },
};
