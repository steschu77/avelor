// The filter bar's box, Filter by words (ui.md#words): the lenses keep
// what holds every word, as the host finds it (`search`, on the channel
// `search`), and the rest drops out (`matchesFilter`). The answer comes a
// little after the typing; until then the lenses keep the last one. It is
// asked again while the entities change, so an edit's new words count. In a
// lens that doesn't follow the words the box is faint and takes no typing.

import { $ } from '../core/dom.js';
import { registerAction } from '../core/actions.js';
import { rpcCall } from '../core/rpc.js';
import { t } from '../core/text.js';
import { lensFollows } from '../model/filter.js';
import { canRun, showError, store, vaultOpen } from '../model/state.js';
import { closeVaultArea } from '../ui/page.js';
import { selectFilter } from './selection.js';

// At most one search this often, with the words as they are then.
const SEARCH_EVERY_MS = 120;

const boxEl = $('words-box');
const inputEl = $('words-input');

let searchTimer = null;

inputEl.addEventListener('input', () => {
  const words = inputEl.value;
  selectFilter(words.trim() ? {} : { words: null }, { words });
});

// Esc empties the box, a second one leaves it: the box's own, not the open
// vault page's or the panel's (core/actions.js skips a key handled).
inputEl.addEventListener('keydown', ev => {
  if (ev.key !== 'Escape') return;
  ev.preventDefault();
  if (inputEl.value) clearWords();
  else inputEl.blur();
});

$('words-clear').addEventListener('click', () => {
  clearWords();
  inputEl.focus();
});

// The box empty, its answer gone from the filter.
function clearWords() {
  selectFilter({ words: null }, { words: '' });
}

// Ctrl+F goes to the box, but not from an editor or a field, where it is
// to find within what is typed. What covers the lens, a vault page or the
// panel at full width, gives way first.
registerAction({
  id: 'words.focus', group: 'filter', title: t('words.placeholder'), icon: '#i-search',
  also: t('words.also'),
  shortcut: 'Ctrl+F', outsideFields: true,
  when: () => vaultOpen() && lensFollows('words'),
  run: () => {
    closeVaultArea();
    if (store.getState().panel_size === 'expanded') store.setState({ panel_size: 'normal' });
    inputEl.focus();
    inputEl.select();
  },
});

// The box shows the words, marked while they filter.
store.subscribe(state => state.words, words => {
  if (inputEl.value !== words) inputEl.value = words;
  boxEl.classList.toggle('is-on', Boolean(words.trim()));
  searchSoon();
});
store.subscribe([state => state.entities_rev, state => state.saved_rev], searchSoon);
store.subscribe(state => state.selected_lens, () => {
  const follows = lensFollows('words');
  boxEl.classList.toggle('is-unused', !follows);
  boxEl.title = follows ? '' : t('filter.unused');
  inputEl.readOnly = !follows;
});

function searchSoon() {
  if (!store.getState().words.trim()) {
    clearTimeout(searchTimer);
    searchTimer = null;
    return;
  }
  searchTimer ??= setTimeout(search, SEARCH_EVERY_MS);
}

// Ask for the words as they are; the answer counts while they still are.
function search() {
  searchTimer = null;
  const { words: text } = store.getState();
  if (!text.trim() || !canRun('search')) return;
  rpcCall('search', { text, by: 'filter' }, { channel: 'search' }).then(({ terms, hits }) => {
    if (store.getState().words !== text) return;
    const byId = new Map(hits.map(({ id, excerpt, where }) => [id, { excerpt, where }]));
    store.setState({ filter: { ...store.getState().filter, words: { text, terms, hits: byId } } });
  }, e => {
    if (e.code !== 'superseded' && e.code !== 'cancelled') showError(e.message);
  });
}
