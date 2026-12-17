// Closing the app, the page's side: saving.md#closing-the-app.

import { rpcCall, rpcOn } from '../core/rpc.js';
import { store } from '../model/state.js';
import { savesInFlight } from '../model/documents.js';
import { leaveEditModes } from './header.js';

rpcOn('close', ({ id }) => {
  leaveEditModes();
  Promise.allSettled([...savesInFlight]).then(() => {
    const ready = store.getState().conflicts.length === 0;
    rpcCall('close_ready', { id, ready });
  });
});
