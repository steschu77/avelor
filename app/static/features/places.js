// Places of the page that Show me marks, for the lessons (lessons.js) and the
// sample's puzzles (puzzles.js).

import { store } from '../model/state.js';

export const lensTab = lens => document.querySelector(`#lens-tabs [data-lens="${lens}"]`);

// What `find()` gives in the lens `lens`, whose tab comes first.
export const inLens = (lens, find) => (store.getState().selected_lens === lens ? find() : lensTab(lens));

// `el` of the vault panel; while its section is folded, the section's name.
export function inVaultPanel(el) {
  let part = el?.closest('.sidebar__scroll > *');
  if (!part?.hidden) return el;
  while (part && !part.matches('.nav-section')) part = part.previousElementSibling;
  return part;
}
