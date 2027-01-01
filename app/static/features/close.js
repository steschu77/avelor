// Closing the app, the page's side: saving.md#closing-the-app.

import { rpcCall, rpcOn } from '../core/rpc.js';
import { store } from '../model/state.js';
import { savesInFlight } from '../model/documents.js';
import { leaveEditModes } from './lenses/topic-page.js';
import { leaveNewCard } from './panel/panel.js';

rpcOn('close', ({ id }) => {
  document.activeElement?.blur(); // a title or a field being typed is saved
  leaveEditModes();
  leaveNewCard();
  Promise.allSettled([...savesInFlight]).then(() => {
    const ready = store.getState().conflicts.length === 0;
    rpcCall('close_ready', { id, ready });
  });
});
