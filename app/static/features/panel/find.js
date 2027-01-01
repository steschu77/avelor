// The panel's find strip (panel.md#find): while the vault panel's words
// filter (ui.md#words), or an entry was opened by the words in its text
// (Go to, ui.md#go-to), the cards shown mark them -- CSS highlights over
// their text, so the editor's DOM stays the file's -- and the strip counts
// them and steps through them, F3 and Shift+F3. Only where a search reads:
// a card's title, its details, its labels and its text, a chat's messages.

import { $, oncePerFrame } from '../../core/dom.js';
import { registerAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { store } from '../../model/state.js';
import { termsRegex } from '../../ui/marks.js';

const READ = '.msg .doc-title, .msg .props, .msg .chip--label, .msg .editor, #panel-chat .chat__messages .editor';
const VIEWS = ['panel-doc-view', 'panel-new-view', 'panel-thread-view', 'panel-day-view', 'panel-leg-view', 'panel-chat-view'].map($);

const findEl = $('find');
const queryEl = $('find-q');
const countEl = $('find-n');
const stepBtns = [$('find-prev'), $('find-next')];

// An older web view (WebKitGTK before 2.42) draws no highlights; the strip
// still counts and steps.
const highlights = globalThis.CSS?.highlights;

let ranges = [];
let current = 0;
// A new selection or new words start at the first mark of the selected card,
// once it is there: its text may come later.
let startOver = true;
// The words the entry `id` was opened by, { id, text, terms }: before the
// filter's, until something else is selected or the filter's words change.
let opened = null;
const wordsNow = () => opened ?? store.getState().filter.words;

const scheduleMark = oncePerFrame(mark);
const observer = new MutationObserver(scheduleMark);
for (const view of VIEWS) observer.observe(view, { childList: true, subtree: true, characterData: true });

const restart = () => {
  startOver = true;
  scheduleMark();
};
store.subscribe(state => state.filter.words, () => {
  opened = null;
  restart();
});
store.subscribe([
  state => state.selected_entity, state => state.selected_thread, state => state.selected_day?.getTime(),
], ([id]) => {
  if (id !== opened?.id) opened = null;
  restart();
});
registerAction({
  id: 'find.mark',
  run: words => {
    opened = words;
    restart();
  },
});

stepBtns[0].addEventListener('click', () => step(-1));
stepBtns[1].addEventListener('click', () => step(1));
const stepping = () => !findEl.hidden && store.getState().panel_size !== 'closed';
registerAction({
  id: 'find.next', group: 'filter', title: t('find.next_match'), icon: '#i-chevron-down', also: t('find.also'),
  shortcut: 'F3', where: 'panel', when: stepping, run: () => step(1),
});
registerAction({
  id: 'find.previous', group: 'filter', title: t('find.previous_match'), icon: '#i-chevron-up', also: t('find.also'),
  shortcut: 'Shift+F3', where: 'panel', when: stepping, run: () => step(-1),
});

// The parts of the shown cards a search reads, none inside another.
function readParts() {
  const parts = VIEWS.filter(view => !view.hidden).flatMap(view => [...view.querySelectorAll(READ)]);
  return parts.filter(part => !parts.some(other => other !== part && other.contains(part)));
}

function mark() {
  const words = wordsNow();
  if (!words && !ranges.length && findEl.hidden) return;
  ranges = [];
  const parts = readParts();
  if (words) {
    const pattern = termsRegex(words.terms);
    for (const part of parts) {
      const walker = document.createTreeWalker(part, NodeFilter.SHOW_TEXT);
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        for (const match of node.data.matchAll(pattern)) {
          const range = new Range();
          range.setStart(node, match.index);
          range.setEnd(node, match.index + match[0].length);
          ranges.push(range);
        }
      }
    }
  }
  findEl.hidden = !words || !parts.length;
  if (startOver) {
    const card = VIEWS.find(view => !view.hidden)?.querySelector('.msg[aria-selected="true"]');
    const first = ranges.findIndex(range => !card || card.contains(range.startContainer));
    current = Math.max(0, first);
    startOver = first < 0;
    show(!startOver);
  } else {
    current = Math.min(current, Math.max(0, ranges.length - 1));
    show(false);
  }
}

// Draw the marks and the strip; `scroll` brings the current mark into
// view if it is out of it.
function show(scroll) {
  const shown = !findEl.hidden && ranges.length > 0;
  highlights?.set('words', new Highlight(...(shown ? ranges : [])));
  highlights?.set('word-current', new Highlight(...(shown ? [ranges[current]] : [])));
  if (findEl.hidden) return;
  queryEl.textContent = wordsNow().text.trim();
  countEl.textContent = ranges.length ? t('find.count', { at: current + 1, n: ranges.length }) : t('find.none');
  for (const btn of stepBtns) btn.setAttribute('aria-disabled', String(ranges.length < 2));
  if (scroll && shown) scrollToCurrent();
}

function scrollToCurrent() {
  const range = ranges[current];
  const list = range.startContainer.parentElement?.closest('.msg-list, .chat__messages');
  if (!list) return;
  const at = range.getBoundingClientRect();
  const box = list.getBoundingClientRect();
  if (at.top < box.top || at.bottom > box.bottom) {
    range.startContainer.parentElement.scrollIntoView({ block: 'center', behavior: 'instant' });
  }
}

function step(by) {
  if (ranges.length < 2) return;
  current = (current + by + ranges.length) % ranges.length;
  startOver = false;
  show(true);
}
