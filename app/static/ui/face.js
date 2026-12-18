// A contact's face (ui.md#faces): the initials of its name in a circle,
// its tint (tokens.css) from its id, so it stays when the name changes; an
// organization's in a square.

import { accEl } from '../core/dom.js';

// `size`: 'sm' in a row and the card's head, 'lg' on a tile.
export function faceEl(doc, size = 'sm') {
  const org = doc.contact?.type === 'org';
  const face = accEl('span', `face${size === 'sm' ? '' : ` face--${size}`}${org ? ' face--org' : ''}`, initialsOf(doc.title));
  face.style.setProperty('--face-tint', `var(--c-face-${tintOf(doc.doc_id)})`);
  face.setAttribute('aria-hidden', 'true');
  return face;
}

// The first letter or digit of a name's first and last word, "?" for none.
function initialsOf(title) {
  const firsts = String(title ?? '').split(/\s+/).map(word => /[\p{L}\p{N}]/u.exec(word)?.[0]).filter(Boolean);
  if (!firsts.length) return '?';
  return (firsts.length > 1 ? firsts[0] + firsts.at(-1) : firsts[0]).toLocaleUpperCase();
}

// One of the eight tints, by FNV-1a over the id's characters.
function tintOf(id) {
  let hash = 2166136261;
  for (const char of String(id ?? '')) hash = Math.imul(hash ^ char.charCodeAt(0), 16777619);
  return (hash >>> 0) % 8;
}
