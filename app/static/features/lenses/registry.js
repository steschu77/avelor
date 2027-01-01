// The lenses (ui.md#lenses): the main view's tabs, one lens shown at a
// time (`selected_lens`, `selectLens`), the one shown last again on start
// (`restoreLens`). A lens registers its element and, if it shows entities, its
// render (`registerLens`); what of the filter it follows, model/filter.js says.

import { $, oncePerFrame } from '../../core/dom.js';
import { registerAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { savePrefs, store } from '../../model/state.js';
import { tabStrip, tieTab } from '../../ui/tab-strip.js';
import { selectLens } from '../selection.js';

const lensViewEls = {}; // lens id -> its element in the main view

// The tabs: an arrow only moves the focus. The Assistant's lens takes
// the focus once shown, which would end the way there, so Enter or Space shows
// it.
const tabsEl = $('lens-tabs');
const tabEls = new Map([...tabsEl.children].map(tabEl => [tabEl.dataset.lens, tabEl]));
const markTab = tabStrip(tabsEl);
markTab(tabEls.get(store.getState().selected_lens));

// The lenses showing entities render at most once per frame, and only the
// visible one: `invalidateLenses` marks the named lenses (all by default)
// stale, and a hidden one renders when its tab is selected. A scan sends an
// `entity` event per file.
const lensRenders = {}; // lens id -> its render
const staleLenses = new Set();

// `el`: the lens's part of the main view, shown while its tab is selected;
// `render()`: the render of a lens that shows entities.
export function registerLens(id, el, render) {
  lensViewEls[id] = el;
  tieTab(tabEls.get(id), el);
  if (render) lensRenders[id] = render;
  el.hidden = id !== store.getState().selected_lens;
}

const scheduleRenderLens = oncePerFrame(() => {
  const lens = store.getState().selected_lens;
  if (staleLenses.delete(lens)) lensRenders[lens]();
});

export function invalidateLenses(...lenses) {
  for (const lens of lenses.length ? lenses : Object.keys(lensRenders)) staleLenses.add(lens);
  scheduleRenderLens();
}

store.subscribe(state => state.selected_lens,
  selected_lens => {
    markTab(tabEls.get(selected_lens));
    for (const [lens, el] of Object.entries(lensViewEls)) {
      el.hidden = lens !== selected_lens;
    }
    scheduleRenderLens();
  });

// Show the lens shown last (once the lenses are registered); one that no
// longer exists leaves the first, the Dashboard. From then on the lens shown
// is remembered (the `lens` preference).
export function restoreLens() {
  const { lens } = store.getState().prefs;
  if (lens && lensViewEls[lens]) store.setState({ selected_lens: lens });
  store.subscribe(state => state.selected_lens, selected_lens => {
    if (store.getState().prefs.lens !== selected_lens) savePrefs({ lens: selected_lens });
  });
}

for (const [lens, tabEl] of tabEls) tabEl.addEventListener('click', () => selectLens(lens));

// Ctrl+1, Ctrl+2, ... show the lenses in the tabs' order.
[...tabEls].forEach(([lens, tabEl], i) => registerAction({
  id: `lens.${lens}`, group: 'go', title: tabEl.textContent, icon: '#i-arrow-right',
  place: 'lens', end: () => t('palette.lens'), shortcut: `Ctrl+${i + 1}`,
  run: () => selectLens(lens),
}));
