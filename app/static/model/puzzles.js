// The sample's puzzles (ui.md#puzzles): what each asks for, step by step, in
// the entries of `app/sample`, found by their ids, which the forge keeps. The
// card and how far one is are the lessons' (model/lessons.js); a puzzle with
// answers is solved by the right one, so its last step is never done.

import { entities, topics } from './entities.js';
import { store } from './state.js';
import { transactionById } from './bank.js';

export const TITLE = '014e117b-c180-76ab-ae61-05bde63204df';
export const MONEY_PIT = '01a0029c-68c0-78e7-b78c-f9fbd8ef7947';
export const REFUNDS = ['01a1d5a3-2000-7d35-81a4-6e101d4e755f', '01a20922-b800-7bef-8dcf-0e197d15ef2a'];
export const MOVERS = ['01a191d4-ba00-7aff-9207-fa7e79df98e4', '01a1920b-a880-7313-9da1-fd570a3b7d0f'];
export const MOVING_MONTH = '2026-10';
export const FAMILY = '01a072c5-2d80-7a74-8ef6-81086e3607e6';
export const ELEANOR = '014ded8a-b4c0-7995-b13f-cccde7526e83';
const SHELBY = '01a0ad19-94d0-7154-aff4-4d66e7177728';

const opened = id => ({ selected_entity }) => selected_entity === id;
const byAnswer = { done: () => false };

// `needs`: the entries without which a puzzle can't be solved.
export const PUZZLES = [
  {
    id: 'title', needs: [TITLE],
    steps: [
      { done: state => state.selected_lens === 'documents' || opened(TITLE)(state) },
      { done: state => /titl/i.test(state.words) || opened(TITLE)(state) },
      { done: opened(TITLE) },
    ],
  },
  {
    id: 'deposit', needs: [MONEY_PIT, ...REFUNDS],
    steps: [
      { done: ({ selected_lens, shown_topic, filter }) => (selected_lens === 'topics' && shown_topic === MONEY_PIT) || filter.topics.includes(MONEY_PIT) },
      { done: ({ selected_lens, filter }) => selected_lens === 'bank' && filter.topics.includes(MONEY_PIT) },
      byAnswer,
    ],
  },
  {
    id: 'movers', needs: [...MOVERS, FAMILY],
    steps: [
      { done: ({ selected_lens, calendar_month }) => selected_lens === 'calendar' && calendar_month === MOVING_MONTH },
      // the ones opened so far, in any order
      {
        seen: ({ selected_entity }, before) => MOVERS.filter(id => id === selected_entity || before?.includes(id)),
        done: (state, seen) => seen.length === MOVERS.length,
      },
      { done: ({ selected_lens, words }) => selected_lens === 'documents' && /mover/i.test(words) },
      { done: opened(FAMILY) },
      byAnswer,
    ],
  },
  {
    id: 'shelby', needs: [ELEANOR, SHELBY],
    steps: [
      { done: ({ selected_lens, shown_topic }) => selected_lens === 'topics' && shown_topic === ELEANOR },
      { done: opened(SHELBY) },
      byAnswer,
    ],
  },
];

// Whether the sample still has all that the puzzle `id` needs: the user may
// have deleted some of it.
export function canSolve(id) {
  const { needs } = PUZZLES.find(puzzle => puzzle.id === id);
  return store.getState().vault_state !== 'open'
    || needs.every(need => entities.has(need) || topics.has(need) || Boolean(transactionById(need)));
}
