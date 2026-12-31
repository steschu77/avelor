// What the Sources page shows, for the modules of its panes
// (google-accounts.js, folders.js): `selected`, the store's `shown_source`, an
// account's or a watch's id, 'new:google' or 'new:<watch type>' for a new
// one's pane, or null; `focusDraft`, whether a new pane's first field takes
// the focus once the pane is built; `redraw`, the page's scheduler
// (sources-page.js).

import { store } from '../../model/state.js';

export const sourceShown = {
  get selected() { return store.getState().shown_source; },
  set selected(id) { store.setState({ shown_source: id }); },
  focusDraft: false,
  redraw: () => {},
};
