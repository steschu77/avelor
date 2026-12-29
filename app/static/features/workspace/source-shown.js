// What the Sources page shows, for the modules of its panes
// (google-accounts.js, folders.js): `selected`, an account's or a watch's id,
// 'new:google' or 'new:<watch type>' for a new one's pane, or null;
// `focusDraft`, whether a new pane's first field takes the focus once the
// pane is built; `redraw`, the page's scheduler (sources-page.js).
export const sourceShown = { selected: null, focusDraft: false, redraw: () => {} };
