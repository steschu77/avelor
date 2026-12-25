// Contacts' photos (vault.md#contact) as `data:` URLs: asked of the host
// when a face needs one (`contact_photos`), those asked for in the same
// moment together, and kept until another vault is read. One the host says
// changed (`contact_photo`), or whose contact names another file now, is
// asked for again, the old one shown until the new one comes.

import { rpcCall, rpcOn } from '../core/rpc.js';
import { entities } from './entities.js';

const photos = new Map(); // id -> { url (null without one), name (the file its contact named) }
const stale = new Set(); // ids whose photo changed since it came
const asked = new Set(); // ids to ask for at the end of this moment
const waiting = new Set(); // ids asked for, not answered yet
const listeners = new Set();

// The photo of the contact `id`: its `data:` URL, null without one, or
// undefined before the host sent it. One not there or changed since is
// asked for now.
export function photoOf(id) {
  const known = photos.get(id);
  if ((!known || stale.has(id)) && !waiting.has(id) && !asked.has(id)) {
    if (!asked.size) queueMicrotask(askHost);
    asked.add(id);
  }
  return known?.url;
}

// Call `fn(id)` whenever the photo of `id` came or changed.
export function onPhoto(fn) {
  listeners.add(fn);
}

// A call that fails leaves its ids to be asked for again by the next face.
function askHost() {
  const ids = [...asked];
  asked.clear();
  for (const id of ids) waiting.add(id);
  rpcCall('contact_photos', { ids }).then(urls => {
    for (const id of ids) {
      if (!waiting.delete(id)) continue;
      photos.set(id, { url: urls?.[id] ?? null, name: entities.get(id)?.contact?.photo });
      stale.delete(id);
      for (const fn of listeners) fn(id);
    }
  }, () => {
    for (const id of ids) waiting.delete(id);
  });
}

// A photo asked for before it changed is dropped when it comes.
function changed(id) {
  stale.add(id);
  waiting.delete(id);
  for (const fn of listeners) fn(id);
}

rpcOn('contact_photo', ({ id }) => changed(id));
rpcOn('entity', meta => {
  const known = photos.get(meta.id);
  if (known && known.name !== meta.contact?.photo) changed(meta.id);
});
rpcOn('entity_deleted', ({ id }) => {
  photos.delete(id);
  stale.delete(id);
});
rpcOn('vault', ({ state }) => {
  if (state !== 'indexing') return;
  photos.clear();
  stale.clear();
  waiting.clear();
});
