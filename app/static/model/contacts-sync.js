// What waits to be reviewed of Google's contacts (accounts.md#contacts-sync):
// each account's last read, from its auto-sync (`contacts_waiting`) or
// Import contacts, and how many of its rows wait (`waitingCount`), counted
// when asked and again once the vault's contacts changed. An import of the
// account reviews its read; another vault drops them all.

import { rpcOn } from '../core/rpc.js';
import { waitingCount } from './contacts-import.js';

const reads = new Map(); // account -> its last read
const counts = new Map(); // account -> how many wait, since the contacts last changed
const listeners = new Set();

// How many of `account`'s contacts wait to be reviewed; 0 without a read.
export function waitingOf(account) {
  const read = reads.get(account);
  if (!read) return 0;
  if (!counts.has(account)) counts.set(account, waitingCount(read));
  return counts.get(account);
}

// Call `fn()` whenever a read came or went.
export function onWaiting(fn) {
  listeners.add(fn);
}

// `read`, as `contacts_read` answers, is `account`'s last.
export function keepRead(account, read) {
  reads.set(account, read);
  changed();
}

// An import of `account` reviewed its read.
export function reviewed(account) {
  if (reads.delete(account)) changed();
}

function changed() {
  counts.clear();
  for (const fn of listeners) fn();
}

rpcOn('contacts_waiting', ({ account, read }) => keepRead(account, read));
rpcOn('entity', meta => {
  if (meta.kind === 'contact') counts.clear();
});
rpcOn('entity_deleted', () => counts.clear());
rpcOn('vault', ({ state }) => {
  if (state !== 'indexing' || !reads.size) return;
  reads.clear();
  changed();
});
